//! C++ tıklama motorunun güvenli Rust sarmalayıcısı.
use ac_core::settings::Button;
use std::ffi::c_void;
use std::ptr::NonNull;

#[repr(C)]
struct RawConfig {
    cps: f64,
    button: i32,
    fixed: i32,
    x: i32,
    y: i32,
    hold_vk: i32,
    dry_run: i32,
    duty: i32,
}

#[repr(C)]
#[derive(Default)]
struct RawStats {
    sent: u64,
    measured_cps: f64,
    running: i32,
    error: u32,
}

#[link(name = "acengine", kind = "static")]
unsafe extern "C" {
    fn ac_create(gate: *const u16) -> *mut c_void;
    fn ac_destroy(engine: *mut c_void);
    #[cfg(test)]
    fn ac_physical_button(button: i32, swapped: i32) -> i32;
    #[cfg(test)]
    fn ac_is_app_class(name: *const u16) -> i32;
    fn ac_configure(engine: *mut c_void, config: *const RawConfig);
    fn ac_start(engine: *mut c_void);
    fn ac_stop(engine: *mut c_void);
    fn ac_stats(engine: *mut c_void, stats: *mut RawStats);
    #[cfg(test)]
    fn ac_next_due(due: i64, interval: i64, now: i64) -> i64;
    #[cfg(test)]
    fn ac_hold_ticks(interval: i64, duty: i64) -> i64;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    pub cps: f64,
    pub button: Button,
    /// Doluysa her tıklamadan önce imleç buraya taşınır.
    pub fixed: Option<(i32, i32)>,
    /// 0 değilse bu tuş bırakılınca motor kendiliğinden durur.
    pub hold_vk: u16,
    /// Tuşun aralığın yüzde kaçında basılı kalacağı (1-90).
    pub duty: u8,
    /// Zamanlamayı ölçmek için: hiçbir girdi gönderilmez.
    pub dry_run: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub running: bool,
    pub sent: u64,
    pub measured_cps: f64,
    /// 0 değilse `SendInput` hatasıdır.
    pub error: u32,
}

/// Programın iki kopyası aynı adı kullanır.
#[cfg(not(test))]
fn default_gate() -> String {
    "Local\\UMTClicker.click".into()
}

/// Sınamalar birbirini ve açık duran programı bekletmesin.
#[cfg(test)]
fn default_gate() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("Local\\ac-test-{}-{next}", std::process::id())
}

pub struct Engine(NonNull<c_void>);

// SAFETY: C++ tarafındaki her işlev atomik değişkenler ve kilit kullanır.
unsafe impl Send for Engine {}
// SAFETY: aynı gerekçe.
unsafe impl Sync for Engine {}

impl Engine {
    pub fn new() -> std::io::Result<Self> {
        Self::with_gate(&default_gate())
    }

    /// Aynı `gate` adını kullanan motorlar fareye sırayla basar.
    fn with_gate(gate: &str) -> std::io::Result<Self> {
        let gate: Vec<u16> = gate.encode_utf16().chain([0]).collect();
        // SAFETY: sıfır sonlu ad çağrı boyunca yaşıyor; başarısızsa boş gösterici döner.
        NonNull::new(unsafe { ac_create(gate.as_ptr()) })
            .map(Self)
            .ok_or_else(std::io::Error::last_os_error)
    }

    pub fn configure(&self, config: &Config) {
        let (x, y) = config.fixed.unwrap_or_default();
        let raw = RawConfig {
            cps: config.cps,
            button: match config.button {
                Button::Left => 0,
                Button::Right => 1,
                Button::Middle => 2,
            },
            fixed: i32::from(config.fixed.is_some()),
            x,
            y,
            hold_vk: i32::from(config.hold_vk),
            dry_run: i32::from(config.dry_run),
            duty: i32::from(config.duty),
        };
        // SAFETY: tutamaç geçerli, `raw` çağrı boyunca yaşıyor ve kopyalanıyor.
        unsafe { ac_configure(self.0.as_ptr(), &raw) };
    }

    pub fn start(&self) {
        // SAFETY: tutamaç `Drop`a kadar geçerli.
        unsafe { ac_start(self.0.as_ptr()) };
    }

    pub fn stop(&self) {
        // SAFETY: tutamaç `Drop`a kadar geçerli.
        unsafe { ac_stop(self.0.as_ptr()) };
    }

    pub fn stats(&self) -> Stats {
        let mut raw = RawStats::default();
        // SAFETY: tutamaç geçerli, `raw` yazılabilir.
        unsafe { ac_stats(self.0.as_ptr(), &mut raw) };
        Stats {
            running: raw.running != 0,
            sent: raw.sent,
            measured_cps: raw.measured_cps,
            error: raw.error,
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: bir kez çağrılır; iş parçacığını bekleyip belleği bırakır.
        unsafe { ac_destroy(self.0.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(attributes: *const c_void, owned: i32, name: *const u16) -> *mut c_void;
        fn ReleaseMutex(mutex: *mut c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    fn dry(cps: f64) -> Config {
        Config {
            cps,
            button: Button::Left,
            fixed: None,
            hold_vk: 0,
            duty: 10,
            dry_run: true,
        }
    }

    #[test]
    fn schedule_does_not_drift_or_burst() {
        // SAFETY: yan etkisiz saf işlevler.
        unsafe {
            assert_eq!(ac_next_due(1000, 100, 1050), 1100);
            // Bir aralıktan fazla gecikme: toplu tıklama yerine yeniden başla.
            assert_eq!(ac_next_due(1000, 100, 5000), 5000);
            assert_eq!(ac_hold_ticks(10_000, 10), 1_000);
            assert_eq!(ac_hold_ticks(10_000_000, 90), 9_000_000);
        }
    }

    #[test]
    fn swapped_mouse_buttons_still_click_the_chosen_one() {
        // SAFETY: durumsuz saf işlev.
        let map = |swapped| [0, 1, 2].map(|button| unsafe { ac_physical_button(button, swapped) });
        assert_eq!(map(0), [0, 1, 2]);
        assert_eq!(map(1), [1, 0, 2]);
    }

    #[test]
    fn keeps_the_requested_rate() {
        let engine = Engine::new().unwrap();
        for cps in [18.9, 100.0, 300.0] {
            engine.configure(&dry(cps));
            engine.start();
            let began = Instant::now();
            sleep(Duration::from_secs(3));
            let sent = engine.stats().sent;
            let expected = began.elapsed().as_secs_f64() * cps;
            engine.stop();
            let error = (sent as f64 - expected).abs();
            assert!(error <= expected * 0.02 + 1.0, "{cps}: {sent} / {expected}");
            sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn a_meaningless_speed_does_not_click_without_waiting() {
        let engine = Engine::new().unwrap();
        for cps in [0.0, -1.0, f64::NAN] {
            engine.configure(&dry(cps));
            engine.start();
            sleep(Duration::from_millis(100));
            engine.stop();
            assert_eq!(engine.stats().sent, 1, "{cps}");
            sleep(Duration::from_millis(30));
        }
    }

    #[test]
    fn stops_promptly_even_at_low_speed() {
        let engine = Engine::new().unwrap();
        engine.configure(&dry(0.1));
        engine.start();
        sleep(Duration::from_millis(50));
        assert!(engine.stats().running);
        engine.stop();
        sleep(Duration::from_millis(30));
        let stats = engine.stats();
        assert!(!stats.running);
        assert_eq!(stats.sent, 1);
    }

    #[test]
    fn stop_releases_a_long_hold_at_once() {
        let engine = Engine::new().unwrap();
        engine.configure(&Config {
            duty: 90,
            ..dry(0.1)
        });
        engine.start();
        sleep(Duration::from_millis(100));
        // 9 saniyelik basılı tutma sürüyor. Durdurma onu kesmezse yeni oturum
        // ilk tıklamasını yapamaz.
        engine.stop();
        engine.start();
        sleep(Duration::from_millis(40));
        assert_eq!(engine.stats().sent, 1);
    }

    #[test]
    fn releasing_the_hold_key_ends_a_long_hold() {
        let engine = Engine::new().unwrap();
        engine.configure(&Config {
            duty: 90,
            hold_vk: 0x87,
            ..dry(0.1)
        });
        engine.start();
        sleep(Duration::from_millis(250));
        let stats = engine.stats();
        assert!(!stats.running);
        assert_eq!(stats.sent, 1);
    }

    #[test]
    fn stops_itself_when_the_hold_key_is_up() {
        let engine = Engine::new().unwrap();
        // F24 test sırasında basılı değildir.
        engine.configure(&Config {
            hold_vk: 0x87,
            ..dry(0.1)
        });
        engine.start();
        sleep(Duration::from_millis(250));
        assert!(!engine.stats().running);
    }

    #[test]
    fn a_click_still_held_is_already_counted() {
        let engine = Engine::new().unwrap();
        engine.configure(&Config {
            duty: 90,
            ..dry(0.5)
        });
        engine.start();
        std::thread::sleep(std::time::Duration::from_millis(200));
        engine.stop();
        assert_eq!(engine.stats().sent, 1);
    }

    fn gate(name: &str) -> String {
        format!("Local\\ac-test-{}-{name}", std::process::id())
    }

    #[test]
    fn waits_while_another_copy_holds_the_mouse() {
        let name = gate("held");
        let other = Engine::with_gate(&name).unwrap();
        other.configure(&Config {
            duty: 90,
            ..dry(0.5)
        });
        other.start();
        sleep(Duration::from_millis(100));
        let engine = Engine::with_gate(&name).unwrap();
        engine.configure(&dry(20.0));
        engine.start();
        sleep(Duration::from_secs(1));
        // Uzun basışı bekleyen olunca erken bırakılır; bekleyen aç kalmaz.
        assert!(engine.stats().sent >= 12, "{}", engine.stats().sent);
        assert!(other.stats().running);
    }

    #[test]
    fn never_presses_while_the_gate_is_taken() {
        let name = gate("taken");
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: sıfır sonlu ad; tutamaç aşağıda kapatılır.
        let held = unsafe { CreateMutexW(std::ptr::null(), 1, wide.as_ptr()) };
        let engine = Engine::with_gate(&name).unwrap();
        engine.configure(&dry(100.0));
        engine.start();
        sleep(Duration::from_millis(200));
        assert_eq!(engine.stats().sent, 0);
        engine.stop();
        sleep(Duration::from_millis(30));
        assert!(!engine.stats().running, "stop must work while waiting");
        engine.start();
        // SAFETY: bu iş parçacığının tuttuğu tutamaç.
        unsafe {
            ReleaseMutex(held);
            CloseHandle(held);
        }
        sleep(Duration::from_millis(200));
        assert!(engine.stats().sent > 5);
    }

    #[test]
    fn every_copy_of_the_app_counts_as_its_own_window() {
        let is_app = |class: &str| {
            let wide: Vec<u16> = class.encode_utf16().chain([0]).collect();
            // SAFETY: sıfır sonlu dizge.
            unsafe { ac_is_app_class(wide.as_ptr()) != 0 }
        };
        assert!(is_app("UMTClickerWindow"));
        assert!(!is_app("UMTClickerWindow2"));
        assert!(!is_app("Notepad"));
    }
}
