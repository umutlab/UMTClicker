// Tıklama motoru: kendi iş parçacığı, yüksek çözünürlüklü zamanlayıcı.
// Boştayken olayda uyur (%0 CPU), çalışırken döngüde dönmez.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

#include <atomic>
#include <cstdint>
#include <new>

namespace {

constexpr ULONG_PTR kInjectMarker = 0x41434C4B;  // hooks.rs ile aynı olmalı
constexpr std::int64_t kWatchdogMs = 50;
constexpr DWORD kButtonDown[] = {MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_RIGHTDOWN,
                                 MOUSEEVENTF_MIDDLEDOWN};
constexpr DWORD kButtonUp[] = {MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_MIDDLEUP};

struct Config {
    double cps;
    std::int32_t button;
    std::int32_t fixed;
    std::int32_t x;
    std::int32_t y;
    std::int32_t hold_vk;
    std::int32_t dry_run;
    std::int32_t duty;  // yüzde, 1-90
};

struct Stats {
    std::uint64_t sent;
    double measured_cps;
    std::int32_t running;
    std::uint32_t error;
};

std::int64_t frequency() {
    static const std::int64_t value = [] {
        LARGE_INTEGER f;
        QueryPerformanceFrequency(&f);
        return f.QuadPart;
    }();
    return value;
}

std::int64_t now_ticks() {
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return t.QuadPart;
}

// Mutlak takvim: uyanma gecikmesi birikmez; bir aralıktan fazla gecikirse
// kaçan tıklamalar topluca gönderilmez.
std::int64_t next_due(std::int64_t due, std::int64_t interval, std::int64_t now) {
    const std::int64_t next = due + interval;
    return now > next + interval ? now : next;
}

std::int64_t hold_ticks(std::int64_t interval, std::int64_t duty) {
    return interval * duty / 100;
}

// SendInput fiziksel tuşu basar: "sol ve sağ tuşu değiştir" açıkken seçilen
// tıklama için diğer fiziksel tuş gönderilmelidir.
std::int32_t physical_button(std::int32_t button, bool swapped) {
    return swapped && button < 2 ? 1 - button : button;
}

// Arayüzdeki pencere sınıfı (ui.rs) ile aynı olmalı.
bool is_app_class(const wchar_t* name) { return lstrcmpW(name, L"UMTClickerWindow") == 0; }

// Bu sürecin ya da programın diğer kopyasının penceresi.
bool is_own_window(POINT point) {
    const HWND window = WindowFromPoint(point);
    if (window == nullptr) return false;
    const HWND root = GetAncestor(window, GA_ROOT);
    if ((GetWindowLongW(root, GWL_EXSTYLE) & WS_EX_TRANSPARENT) != 0) return false;
    DWORD owner = 0;
    GetWindowThreadProcessId(root, &owner);
    if (owner == GetCurrentProcessId()) return true;
    wchar_t name[32]{};
    return GetClassNameW(root, name, 32) != 0 && is_app_class(name);
}

class Engine {
public:
    Engine() = default;
    Engine(const Engine&) = delete;
    Engine& operator=(const Engine&) = delete;

    // `gate`: iki kopya tek imleci ve tek fare tuşunu paylaşır; taşıma, basma ve
    // bırakma bu adlı kilit altında yapılır, yoksa tıklama sürüklemeye dönüşür.
    bool open(const wchar_t* gate) {
        gate_ = CreateMutexExW(nullptr, gate, 0, SYNCHRONIZE | MUTEX_MODIFY_STATE);
        wchar_t waiting[96]{};
        if (lstrlenW(gate) < 80) {
            lstrcpyW(waiting, gate);
            lstrcatW(waiting, L".waiting");
            waiting_ = CreateEventExW(nullptr, waiting, 0, SYNCHRONIZE | EVENT_MODIFY_STATE);
        }
        // Açılamazsa (yönetici olan kopyanın nesnesi) sıraya girmeden tıklanır.
        wake_ = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        timer_ = CreateWaitableTimerExW(nullptr, nullptr, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                                        TIMER_ALL_ACCESS);
        // Windows 10 1803 öncesinde yüksek çözünürlük bayrağı yoktur.
        if (timer_ == nullptr) timer_ = CreateWaitableTimerExW(nullptr, nullptr, 0, TIMER_ALL_ACCESS);
        if (wake_ == nullptr || timer_ == nullptr) return false;
        thread_ = CreateThread(nullptr, 64 * 1024, &Engine::entry, this,
                               STACK_SIZE_PARAM_IS_A_RESERVATION, nullptr);
        return thread_ != nullptr;
    }

    ~Engine() {
        quit_.store(true);
        wanted_.store(0);
        if (thread_ != nullptr) {
            SetEvent(wake_);
            WaitForSingleObject(thread_, INFINITE);
            CloseHandle(thread_);
        }
        if (timer_ != nullptr) CloseHandle(timer_);
        if (wake_ != nullptr) CloseHandle(wake_);
        if (gate_ != nullptr) CloseHandle(gate_);
        if (waiting_ != nullptr) CloseHandle(waiting_);
    }

    void configure(const Config& config) {
        AcquireSRWLockExclusive(&lock_);
        config_ = config;
        // Sıfır ya da NaN hız aralığı bozar ve motor beklemeden tıklardı.
        if (!(config_.cps >= 0.1)) config_.cps = 0.1;
        if (config_.cps > 300.0) config_.cps = 300.0;
        if (config_.duty < 1) config_.duty = 1;
        if (config_.duty > 90) config_.duty = 90;
        ReleaseSRWLockExclusive(&lock_);
        dirty_.store(true);
        SetEvent(wake_);
    }

    void start() {
        if (wanted_.load() != 0) return;
        sent_.store(0);
        error_.store(0);
        std::uint32_t session = last_session_.fetch_add(1) + 1;
        if (session == 0) session = last_session_.fetch_add(1) + 1;
        wanted_.store(session);
        SetEvent(wake_);
    }

    void stop() {
        wanted_.store(0);
        SetEvent(wake_);
    }

    Stats stats() const {
        const bool running = wanted_.load() != 0;  // motor kendi durunca da `false` olur
        return {sent_.load(), running ? measured_.load() : 0.0, running ? 1 : 0, error_.load()};
    }

private:
    static DWORD WINAPI entry(void* self) {
        static_cast<Engine*>(self)->loop();
        return 0;
    }

    void loop() {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        while (!quit_.load()) {
            if (const std::uint32_t session = wanted_.load(); session != 0) {
                run(session);
            } else {
                // Bırakılamamış tuş varsa (kilit ekranı, UAC) yeniden dene.
                release_pending();
                WaitForSingleObject(wake_, pending_up_ != 0 ? 100 : INFINITE);
            }
        }
        release_pending();
    }

    bool active(std::uint32_t session) const {
        return wanted_.load(std::memory_order_relaxed) == session;
    }

    // Motor yalnızca kendi oturumunu durdurur; bu arada başlatılan yenisi sürer.
    void finish(std::uint32_t session) { wanted_.compare_exchange_strong(session, 0); }

    Config snapshot() {
        AcquireSRWLockShared(&lock_);
        const Config copy = config_;
        ReleaseSRWLockShared(&lock_);
        return copy;
    }

    void run(std::uint32_t session) {
        const std::int64_t freq = frequency();
        dirty_.store(false);
        Config config = snapshot();
        std::int64_t interval = static_cast<std::int64_t>(static_cast<double>(freq) / config.cps);
        const std::int64_t started = now_ticks();
        std::int64_t due = started;
        std::int64_t window_start = started;
        std::uint64_t window_count = 0;
        measured_.store(0.0);

        while (active(session)) {
            std::int64_t now = now_ticks();
            if (dirty_.exchange(false)) {
                config = snapshot();
                interval = static_cast<std::int64_t>(static_cast<double>(freq) / config.cps);
                if (due > now + interval) due = now + interval;
            }
            const std::int64_t watchdog = freq * kWatchdogMs / 1000;
            if (released(config, now - started)) {
                finish(session);
                break;
            }
            if (now < due) {
                const bool watch = config.hold_vk != 0 && due - now > watchdog;
                wait_until(watch ? now + watchdog : due);
                continue;
            }
            if (!click(config, interval, session, started)) break;
            if (now - window_start >= freq && window_count > 0) {
                measured_.store(static_cast<double>(window_count) * static_cast<double>(freq) /
                                static_cast<double>(now - window_start));
                window_start = now;
                window_count = 0;
            }
            ++window_count;
            due = next_due(due, interval, now_ticks());
        }
        measured_.store(0.0);
    }

    // `false`: girdi gönderilemedi, motor durur.
    bool click(const Config& config, std::int64_t interval, std::uint32_t session,
               std::int64_t started) {
        if (!enter(session)) return true;  // beklerken durduruldu
        const bool ok = press(config, interval, session, started);
        if (gate_ != nullptr) ReleaseMutex(gate_);
        return ok;
    }

    bool enter(std::uint32_t session) {
        if (gate_ == nullptr) return true;
        // Bırakılmadan kapanan kopyanın kilidi de (WAIT_ABANDONED) alınmış sayılır.
        const auto taken = [](DWORD r) { return r == WAIT_OBJECT_0 || r == WAIT_ABANDONED; };
        DWORD result = WaitForSingleObject(gate_, 0);
        while (!taken(result) && active(session)) {
            if (waiting_ != nullptr) SetEvent(waiting_);
            const HANDLE handles[] = {wake_, gate_};
            result = WaitForMultipleObjects(2, handles, FALSE, 100);
            if (result == WAIT_OBJECT_0) result = WAIT_TIMEOUT;  // uyandırıldı
            else if (result == WAIT_OBJECT_0 + 1 || result == WAIT_ABANDONED_0 + 1)
                result = WAIT_OBJECT_0;
        }
        if (!taken(result)) return false;
        if (waiting_ != nullptr) ResetEvent(waiting_);
        return true;
    }

    bool press(const Config& config, std::int64_t interval, std::uint32_t session,
               std::int64_t started) {
        const std::int64_t length = hold_ticks(interval, config.duty);
        // Önceki oturumdan basılı kalan tuş bırakılmadan yenisine basılmaz.
        release_pending();
        if (pending_up_ != 0) return fail(session);
        // Basış anında sayılır: durdurma hemen ardından okusa da eksik kalmaz.
        if (config.dry_run != 0) {
            sent_.fetch_add(1, std::memory_order_relaxed);
            hold(config, length, session, started);
            return true;
        }
        POINT point{config.x, config.y};
        if (config.fixed == 0 && !GetCursorPos(&point)) return true;
        if (is_own_window(point)) return true;  // Durdur düğmesi erişilebilir kalsın.
        if (config.fixed != 0 && !SetCursorPos(point.x, point.y)) return fail(session);
        const std::int32_t button =
            physical_button(config.button, GetSystemMetrics(SM_SWAPBUTTON) != 0);
        if (!send(kButtonDown[button])) return fail(session);
        sent_.fetch_add(1, std::memory_order_relaxed);
        hold(config, length, session, started);
        // Tuş her durumda bırakılır; basılı kalmamalı.
        if (!send(kButtonUp[button])) {
            pending_up_ = kButtonUp[button];
            return fail(session);
        }
        return true;
    }

    static bool send(DWORD flags) {
        INPUT input{};
        input.type = INPUT_MOUSE;
        input.mi.dwFlags = flags;
        input.mi.dwExtraInfo = kInjectMarker;
        return SendInput(1, &input, sizeof(INPUT)) == 1;
    }

    void release_pending() {
        if (pending_up_ != 0 && send(pending_up_)) pending_up_ = 0;
    }

    // Basılı tutma saniyeler sürebilir: durdurma ve basılı tutma tuşu onu keser,
    // ayar değişikliği (`wake_`) kesmez.
    void hold(const Config& config, std::int64_t ticks, std::uint32_t session,
              std::int64_t started) {
        const std::int64_t watchdog = frequency() * kWatchdogMs / 1000;
        std::int64_t end = now_ticks() + ticks;
        const std::int64_t shortest = now_ticks() + frequency() / 100;  // 10 ms
        while (active(session)) {
            const std::int64_t now = now_ticks();
            if (now >= end) return;
            if (released(config, now - started)) return;
            const std::int64_t step = end - now > watchdog ? now + watchdog : end;
            // Diğer kopya sıra bekliyorsa uzun basış kısaltılır.
            if (wait_until(step, waiting_) && end > shortest) end = shortest;
        }
    }

    static bool released(const Config& config, std::int64_t running_for) {
        return config.hold_vk != 0 && running_for >= frequency() * kWatchdogMs / 1000 &&
               (GetAsyncKeyState(config.hold_vk) & 0x8000) == 0;
    }

    bool arm(std::int64_t ticks) {
        if (ticks <= 0) return false;
        LARGE_INTEGER due;
        due.QuadPart = -(ticks * 10'000'000 / frequency());  // 100 ns, göreli
        return due.QuadPart != 0 && SetWaitableTimer(timer_, &due, 0, nullptr, nullptr, FALSE);
    }

    bool fail(std::uint32_t session) {
        const DWORD code = GetLastError();
        // Durum "durdu" görünmeden önce hata yazılmış olmalı.
        if (active(session)) error_.store(code != 0 ? code : ERROR_ACCESS_DENIED);
        finish(session);
        return false;
    }

    // Zaman dolunca, `wake_` ya da `extra` işaretlenince döner; `extra` ise `true`.
    bool wait_until(std::int64_t deadline, HANDLE extra = nullptr) {
        if (!arm(deadline - now_ticks())) return false;
        const HANDLE handles[] = {wake_, timer_, extra};
        return WaitForMultipleObjects(extra != nullptr ? 3 : 2, handles, FALSE, INFINITE) ==
               WAIT_OBJECT_0 + 2;
    }

    HANDLE wake_ = nullptr;
    HANDLE timer_ = nullptr;
    HANDLE thread_ = nullptr;
    HANDLE gate_ = nullptr;
    HANDLE waiting_ = nullptr;
    SRWLOCK lock_ = SRWLOCK_INIT;
    Config config_{10.0, 0, 0, 0, 0, 0, 0, 10};
    DWORD pending_up_ = 0;  // yalnızca motor iş parçacığı
    std::atomic<bool> quit_{false};
    std::atomic<std::uint32_t> wanted_{0};  // istenen oturum; 0: dur
    std::atomic<bool> dirty_{false};
    std::atomic<std::uint32_t> last_session_{0};
    std::atomic<std::uint32_t> error_{0};
    std::atomic<std::uint64_t> sent_{0};
    std::atomic<double> measured_{0.0};
};

}  // namespace

extern "C" {

void* ac_create(const wchar_t* gate) {
    auto* engine = new (std::nothrow) Engine();
    if (engine != nullptr && !engine->open(gate)) {
        delete engine;
        return nullptr;
    }
    return engine;
}

void ac_destroy(void* engine) { delete static_cast<Engine*>(engine); }

void ac_configure(void* engine, const Config* config) {
    static_cast<Engine*>(engine)->configure(*config);
}

void ac_start(void* engine) { static_cast<Engine*>(engine)->start(); }

void ac_stop(void* engine) { static_cast<Engine*>(engine)->stop(); }

void ac_stats(void* engine, Stats* out) { *out = static_cast<const Engine*>(engine)->stats(); }

std::int64_t ac_next_due(std::int64_t due, std::int64_t interval, std::int64_t now) {
    return next_due(due, interval, now);
}

std::int32_t ac_is_app_class(const wchar_t* name) { return is_app_class(name); }

std::int32_t ac_physical_button(std::int32_t button, std::int32_t swapped) {
    return physical_button(button, swapped != 0);
}

std::int64_t ac_hold_ticks(std::int64_t interval, std::int64_t duty) {
    return hold_ticks(interval, duty);
}

}  // extern "C"
