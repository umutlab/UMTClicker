//! Çerçevesiz pencere: girdi, mesaj döngüsü, motor ve yan etkilerle eşitleme.
use crate::controls::wide;
use crate::draw::{Frame, Renderer};
use crate::hooks::{self, Hooks, RawInput};
use crate::indicator::Indicator;
use crate::instance::{self, Slot};
use crate::logic::{App, CaptureTarget, Outcome, goes_to_field, parse_duty, types_into_ui};
use crate::paths;
use crate::snow::Snow;
use crate::sound::Sounds;
use crate::theme::palette;
use crate::update;
use crate::view::{self, Check, Model, Scene, TITLE_HEIGHT, Tab, View, pick};
use crate::widgets::{
    Field, Id, KeyArm, Kind, Menu, Page, Rect, Slider, ends_edit, focus_next, hit, slider_at,
};
use ac_core::controller::{Action, Event};
use ac_core::cps::{CpsError, parse_rate};
use ac_core::settings::{Mode, Position, Settings, Unit, load, load_or_seed, locked, save};
use ac_core::stats::{Stats, day_number};
use ac_core::update::{Release, UpdateState};
use ac_engine::Engine;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromWindow, PAINTSTRUCT, ScreenToClient,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_INPUT_EVENT: u32 = WM_APP + 1;
const WM_UPDATE: u32 = WM_APP + 2;
/// Diğer kopya bir şey kaydetti ya da kapandı. Veri taşımaz.
const WM_PEER: u32 = WM_APP + 3;
/// Denetim iş parçacığının sonucu. Mesaj işaretçi taşımaz: başka bir süreç
/// aynı mesajı gönderse bile bellek okunmaz.
static FETCHED: Mutex<Option<Option<Option<Release>>>> = Mutex::new(None);
const POLL_TIMER: usize = 1;
const SNOW_TIMER: usize = 2;

struct Ui {
    window: HWND,
    app: App,
    engine: Engine,
    hooks: Option<Hooks>,
    renderer: Renderer,
    view: View,
    scene: Scene,
    path: PathBuf,
    /// Diğer kopyanın ayar dosyası.
    other_path: PathBuf,
    stats: Stats,
    stats_path: PathBuf,
    /// Açılışta geçmiş okunamadı: `stats` yalnızca bu çalışmanın oturumlarıdır.
    stats_partial: bool,
    /// Açılışta ayar dosyası okunamadı; üstüne yazılmaz.
    settings_locked: bool,
    started: Option<Instant>,
    snow: Snow,
    sounds: Sounds,
    indicator: Indicator,
    dpi: u32,
    focus: Option<Id>,
    hover: Option<Id>,
    pressed: Option<Id>,
    dragging: Option<Slider>,
    /// Kutuya yeni girildi: ilk karakter eski metnin yerini alır.
    fresh: bool,
    save_failed: bool,
    armed: KeyArm,
    updates: UpdateState,
    updates_path: PathBuf,
    check: Check,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

/// Durum meşgulse (kendi çağrımızdan doğan iç içe mesaj) yok sayılır; `false` döner.
fn with_ui(action: impl FnOnce(&mut Ui)) -> bool {
    UI.with(|ui| match ui.try_borrow_mut() {
        Ok(mut ui) => match ui.as_mut() {
            Some(ui) => {
                action(ui);
                true
            }
            None => false,
        },
        Err(_) => false,
    })
}

pub fn show_error(text: &str) {
    let (title, text) = (wide("UMTClicker"), wide(text));
    // SAFETY: sıfır sonlu dizgeler çağrı boyunca yaşıyor.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_ICONERROR,
        )
    };
}

fn today() -> u32 {
    // SAFETY: yapı yazılabilir.
    let time = unsafe {
        let mut time = std::mem::zeroed();
        GetLocalTime(&mut time);
        time
    };
    day_number(
        i32::from(time.wYear),
        u32::from(time.wMonth),
        u32::from(time.wDay),
    )
}

fn system_key_name(vk: u16) -> String {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyNameTextW, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW,
    };
    let mut buffer = [0u16; 64];
    // SAFETY: tampon boyutu doğru veriliyor.
    let len = unsafe {
        let scan = MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX);
        let extended = u32::from(scan & 0xFF00 != 0) << 24;
        let lparam = ((scan & 0xFF) << 16 | extended) as i32;
        GetKeyNameTextW(lparam, buffer.as_mut_ptr(), buffer.len() as i32)
    };
    if len > 0 {
        String::from_utf16_lossy(&buffer[..len as usize])
    } else {
        format!("VK {vk}")
    }
}

fn work_area(window: HWND) -> RECT {
    // SAFETY: yapı boyutu doğru veriliyor.
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(
            MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
            &mut info,
        );
        info.rcWork
    }
}

fn usable_dpi(window: HWND, dpi: u32) -> u32 {
    let work = work_area(window);
    view::fit_dpi(dpi, (work.right - work.left, work.bottom - work.top))
}

fn accepts(field: Field, c: char) -> bool {
    match field {
        Field::Rate => c.is_ascii_digit() || c == '.' || c == ',',
        Field::Duty => c.is_ascii_digit(),
        Field::Hex => c.is_ascii_hexdigit(),
    }
}

fn limit(field: Field) -> usize {
    match field {
        Field::Rate => 12,
        Field::Duty => 2,
        Field::Hex => 6,
    }
}

impl Ui {
    fn settings(&self) -> Settings {
        self.app.settings()
    }

    fn pixel_size(&self) -> (i32, i32) {
        let scale = |v: f32| (v * self.dpi as f32 / 96.0).round() as i32;
        (scale(self.scene.size.0), scale(self.scene.size.1))
    }

    fn build(&self) -> Scene {
        let stats = self.engine.stats();
        let model = Model {
            settings: self.settings(),
            view: &self.view,
            running: self.app.running(),
            sent: stats.sent,
            measured: stats.measured_cps,
            capture: self.app.capture(),
            notice: self.app.notice(),
            save_failed: self.save_failed,
            stats: &self.stats,
            today: today(),
            release: self.updates.offer(env!("CARGO_PKG_VERSION")),
            check: self.check,
        };
        view::scene(&model, &system_key_name)
    }

    /// Öğeleri yeniden kurar, gerekirse pencereyi boyutlar ve yeniden çizdirir.
    fn refresh(&mut self) {
        let old = self.scene.size;
        self.scene = self.build();
        if old != self.scene.size {
            self.fit_window();
        }
        // SAFETY: kendi penceremiz.
        unsafe { InvalidateRect(self.window, std::ptr::null(), 0) };
    }

    /// Sol üst köşeyi koruyarak boyutlar; ekrandan taşırmaz.
    fn fit_window(&mut self) {
        let (w, h) = self.pixel_size();
        let work = work_area(self.window);
        let mut rect = RECT::default();
        // SAFETY: kendi penceremiz.
        unsafe {
            GetWindowRect(self.window, &mut rect);
            let x = rect.left.min(work.right - w).max(work.left);
            let y = rect.top.min(work.bottom - h).max(work.top);
            SetWindowPos(
                self.window,
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        // İçeriden doğan WM_SIZE yok sayıldığı için burada uygulanır.
        self.resized();
    }

    fn resized(&mut self) {
        let (w, h) = self.pixel_size();
        self.renderer.resize(w as u32, h as u32);
        self.update_snow();
    }

    fn update_snow(&mut self) {
        let s = self.settings();
        let (w, h) = self.scene.size;
        let count = if s.snow {
            (f32::from(s.snow_amount) * (w * h) / (740.0 * 224.0) / 2.0) as usize
        } else {
            0
        };
        self.snow.resize(count, w, h);
        // SAFETY: yalnızca okuma ve kendi zamanlayıcımız.
        unsafe {
            let visible = IsIconic(self.window) == 0;
            let focused = GetForegroundWindow() == self.window;
            if s.snow && visible && (focused || !s.snow_pause) {
                SetTimer(self.window, SNOW_TIMER, 33, None);
            } else {
                KillTimer(self.window, SNOW_TIMER);
            }
        }
    }

    fn update_pin(&self) {
        let order = if self.settings().pinned {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        // SAFETY: kendi penceremiz.
        unsafe {
            SetWindowPos(
                self.window,
                order,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
    }

    fn update_indicator(&mut self) {
        let s = self.settings();
        if s.indicator && self.app.running() {
            let size = i32::from(s.indicator_size) * self.dpi as i32 / 96;
            self.indicator.show(s.corner, size, s.accent);
        } else {
            self.indicator.hide();
        }
    }

    /// Süren oturumu istatistiğe yazar.
    fn finish_session(&mut self) {
        if let Some(started) = self.started.take() {
            let millis = started.elapsed().as_millis() as u64;
            self.stats.record(today(), self.engine.stats().sent, millis);
            if self.stats_partial
                && let Ok(mut history) = Stats::load(&self.stats_path)
            {
                history.merge(&self.stats);
                self.stats = history;
                self.stats_partial = false;
            }
            // Geçmiş hâlâ okunamıyorsa üstüne yazılmaz; sonraki oturumda denenir.
            if !self.stats_partial {
                // İstatistik kaybı çalışmayı etkilemez; ayar hatası ayrıca gösterilir.
                let _ = self.stats.save(&self.stats_path);
            }
        }
    }

    fn apply(&mut self, outcome: Outcome) {
        if outcome.changed {
            self.engine.configure(&self.app.engine_config());
            if self.dragging.is_none() {
                self.persist();
            }
            let s = self.settings();
            self.sounds.set_volume(s.volume);
            self.update_snow();
        }
        match outcome.action {
            Some(Action::Start) => {
                self.engine.configure(&self.app.engine_config());
                self.engine.start();
                self.started = Some(Instant::now());
                // SAFETY: kendi penceremiz.
                unsafe { SetTimer(self.window, POLL_TIMER, 100, None) };
            }
            Some(Action::Stop) => {
                self.engine.stop();
                // SAFETY: zamanlayıcı yoksa çağrı etkisizdir.
                unsafe { KillTimer(self.window, POLL_TIMER) };
                self.finish_session();
            }
            None => {}
        }
        if let Some(action) = outcome.action
            && self.settings().sound
        {
            self.sounds.play(action == Action::Start);
        }
        if outcome.action.is_some() || outcome.changed {
            self.update_indicator();
        }
        if let Some(hooks) = &self.hooks {
            hooks.set_mouse(self.app.needs_mouse_hook());
        }
        hooks::watch(self.app.capture().is_some(), self.app.watched());
        self.refresh();
    }

    /// Son sürümü arka planda sorar; sonuç `WM_UPDATE` ile döner.
    fn check_update(&mut self) {
        if self.check == Check::Busy {
            return;
        }
        self.check = Check::Busy;
        let window = self.window as usize;
        let spawned = std::thread::Builder::new().spawn(move || {
            let result = update::fetch(update::REPOSITORY);
            if let Ok(mut slot) = FETCHED.lock() {
                *slot = Some(result);
            }
            // SAFETY: pencere kapandıysa mesaj sessizce düşer.
            unsafe { PostMessageW(window as HWND, WM_UPDATE, 0, 0) };
        });
        if spawned.is_err() {
            self.check = Check::Failed;
        }
    }

    fn update_fetched(&mut self) {
        let Some(result) = FETCHED.lock().ok().and_then(|mut slot| slot.take()) else {
            return;
        };
        match result {
            Some(release) => {
                self.check = Check::Done;
                self.change_updates(|u| {
                    u.checked_day = today();
                    u.release = release;
                });
            }
            None => self.check = Check::Failed,
        }
        self.refresh();
    }

    /// Dosya iki kopyanın ortağıdır: önce diğerinin yazdığı okunur, yoksa eski
    /// bilgi onun üstüne yazılırdı.
    fn change_updates(&mut self, change: impl FnOnce(&mut UpdateState)) {
        self.reload_updates();
        change(&mut self.updates);
        // Yazılamazsa yalnızca bir sonraki açılışta yeniden sorulur.
        let _ = self.updates.save(&self.updates_path);
        notify_other_copy(self.window);
    }

    fn reload_updates(&mut self) {
        if self.updates_path.exists() {
            self.updates = UpdateState::load(&self.updates_path);
        }
    }

    /// Diğer kopya ayar ya da güncelleme bilgisi kaydetti.
    fn peer_changed(&mut self) {
        self.reload_updates();
        self.check_shared_key();
        self.refresh();
    }

    fn persist(&mut self) {
        self.save_failed = self.settings_locked || save(&self.path, &self.settings()).is_err();
        self.check_shared_key();
        notify_other_copy(self.window);
    }

    /// Diğer kopya açıksa ve aynı tuşla başlıyorsa uyarı gösterilir.
    fn check_shared_key(&mut self) {
        let shared = other_copy(self.window).is_some()
            && (self.view.second || self.other_path.exists())
            && instance::shares_key(&self.settings(), &load(&self.other_path).0);
        if self.view.shared_key != shared {
            self.view.shared_key = shared;
            self.refresh();
        }
    }

    fn set(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.settings();
        change(&mut settings);
        let outcome = self.app.change(settings);
        self.apply(outcome);
    }

    fn capture(&mut self, target: CaptureTarget) {
        // Yakalanan Boşluk/Enter odaktaki düğmeyi tetiklemesin.
        self.focus = None;
        let outcome = self.app.start_capture(target);
        self.apply(outcome);
    }

    fn edit(&mut self, field: Field) {
        if self.view.editing.as_ref().is_some_and(|e| e.0 == field) {
            return;
        }
        self.commit();
        let text = self.scene.widgets.iter().find_map(|w| match &w.kind {
            Kind::Input { text, .. } if w.id == Some(Id::Input(field)) => Some(text.clone()),
            _ => None,
        });
        self.view.editing = Some((field, text.unwrap_or_default()));
        self.fresh = true;
    }

    /// Düzenlemeyi bitirir; kutu son geçerli değere döner.
    fn commit(&mut self) {
        self.view.editing = None;
        self.view.field_error = None;
        self.app.set_speed_valid(true);
    }

    fn typed(&mut self, c: char) {
        let Some((field, text)) = &mut self.view.editing else {
            return;
        };
        let field = *field;
        if c == '\u{8}' {
            if self.fresh {
                text.clear();
            } else {
                text.pop();
            }
        } else if accepts(field, c) && (self.fresh || text.len() < limit(field)) {
            if self.fresh {
                text.clear();
            }
            text.push(c.to_ascii_uppercase());
        } else {
            return;
        }
        self.fresh = false;
        let text = text.clone();
        self.field_changed(field, &text);
    }

    fn field_changed(&mut self, field: Field, text: &str) {
        let s = self.settings();
        let p = |tr, en| pick(s.lang, tr, en);
        let mut error = None;
        match field {
            Field::Rate => match parse_rate(text, s.unit == Unit::Minute) {
                Ok(rate) => {
                    self.app.set_speed_valid(true);
                    if rate.clamped {
                        error = Some(p("Saniyede 300'e çekildi", "Limited to 300 per second"));
                    }
                    self.set(|s| s.cps = rate.value);
                }
                Err(e) => {
                    self.app.set_speed_valid(false);
                    error = Some(match e {
                        CpsError::Empty => p("Bir hız yazın.", "Enter a speed."),
                        CpsError::Invalid => p(
                            "Yalnızca sayı yazın (ör. 18,9).",
                            "Numbers only (e.g. 18.9).",
                        ),
                        CpsError::TooLow => p("Saniyede en az 0,1.", "At least 0.1 per second."),
                    });
                }
            },
            Field::Duty => match parse_duty(text) {
                Some((duty, clamped)) => {
                    if clamped {
                        error = Some(p("En çok %90; 90'a çekildi", "Limited to 90%"));
                    }
                    self.set(|s| s.duty = duty);
                }
                None => error = Some(p("Görev döngüsü 1-90 arası.", "Duty cycle is 1-90.")),
            },
            Field::Hex => {
                if text.len() == 6
                    && let Ok(accent) = u32::from_str_radix(text, 16)
                {
                    self.set(|s| s.accent = accent);
                }
            }
        }
        self.view.field_error = error.map(String::from);
        self.refresh();
    }

    fn choose(&mut self, menu: Menu, index: u8) {
        let second = index == 1;
        match menu {
            Menu::Unit => self.set(|s| {
                s.unit = if second { Unit::Minute } else { Unit::Second };
            }),
            Menu::Mode => self.set(|s| s.mode = if second { Mode::Hold } else { Mode::Toggle }),
            Menu::Position if second => self.capture(CaptureTarget::Point),
            Menu::Position => self.set(|s| s.position = Position::Cursor),
        }
    }

    fn activate(&mut self, id: Id) {
        // Başka bir öğeye geçmek bekleyen tuş yakalamayı bırakır.
        if self.app.capture().is_some() {
            self.app.cancel_capture();
            self.apply(Outcome::default());
        }
        if ends_edit(id, self.app.speed_valid()) {
            self.commit();
        }
        match id {
            Id::TabSettings | Id::TabClicker => {
                self.view.tab = if id == Id::TabSettings {
                    Tab::Settings
                } else {
                    Tab::Clicker
                };
            }
            Id::Pin => {
                self.set(|s| s.pinned = !s.pinned);
                self.update_pin();
            }
            // Gönderilen değil kuyruğa atılan mesaj: durum boştayken işlensin.
            // SAFETY: kendi penceremiz.
            Id::Minimize => unsafe {
                PostMessageW(self.window, WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
            },
            // SAFETY: kendi penceremiz.
            Id::Close => unsafe {
                PostMessageW(self.window, WM_CLOSE, 0, 0);
            },
            Id::Input(field) => self.edit(field),
            Id::Open(menu) => {
                self.view.menu = Some(menu);
                if self.focus.is_some() {
                    self.focus = Some(Id::Choice(view::menu_selected(menu, &self.settings())));
                }
            }
            Id::Choice(index) => {
                if let Some(menu) = self.view.menu.take() {
                    if self.focus.is_some() {
                        self.focus = Some(Id::Open(menu));
                    }
                    self.choose(menu, index);
                }
            }
            Id::CaptureHotkey => self.capture(CaptureTarget::Hotkey),
            Id::CaptureHold => self.capture(CaptureTarget::HoldKey),
            Id::Mouse(button) => self.set(|s| s.button = button),
            Id::Run => {
                let event = if self.app.running() {
                    Event::UiStop
                } else {
                    Event::UiStart
                };
                let outcome = self.app.event(event);
                self.apply(outcome);
            }
            Id::Nav(page) => self.view.page = page,
            Id::Language(lang) => self.set(|s| s.lang = lang),
            Id::Range(days) => self.view.range = days,
            Id::SetTheme(theme) => self.set(|s| s.theme = theme),
            Id::Accent(accent) => self.set(|s| s.accent = accent),
            Id::Snow => self.set(|s| s.snow = !s.snow),
            Id::SnowPause => self.set(|s| s.snow_pause = !s.snow_pause),
            Id::Indicator => self.set(|s| s.indicator = !s.indicator),
            Id::SetCorner(corner) => self.set(|s| s.corner = corner),
            Id::Sound => self.set(|s| s.sound = !s.sound),
            Id::TestStart => self.sounds.play(true),
            Id::TestStop => self.sounds.play(false),
            Id::ShowUpdate => {
                self.view.tab = Tab::Settings;
                self.view.page = Page::Update;
                self.focus = None;
            }
            Id::UpdateCheck => {
                self.set(|s| s.check_updates = !s.check_updates);
                if self.settings().check_updates {
                    self.check_update();
                }
            }
            Id::CheckNow => {
                // Elle denetleyen atladığı sürümü yeniden görmek ister.
                self.change_updates(|u| u.skipped.clear());
                self.check_update();
            }
            Id::Download => {
                if let Some(release) = &self.updates.release {
                    update::open_page(&release.tag);
                }
            }
            Id::SkipUpdate => {
                if let Some(release) = &self.updates.release {
                    let tag = release.tag.clone();
                    self.change_updates(|u| u.skipped = tag);
                }
                self.focus = None;
            }
            Id::Drag(_) => {}
        }
        self.refresh();
    }

    fn slide(&mut self, slider: Slider, fraction: f32) {
        let (min, max) = view::slider_range(slider);
        let value = (min + fraction * (max - min)).round();
        match slider {
            Slider::SnowAmount => self.set(|s| s.snow_amount = value as u16),
            Slider::IndicatorSize => self.set(|s| s.indicator_size = value as u8),
            Slider::Volume => self.set(|s| s.volume = value as u8),
        }
    }

    fn widget_rect(&self, id: Id) -> Option<Rect> {
        self.scene
            .widgets
            .iter()
            .find(|w| w.id == Some(id))
            .map(|w| w.rect)
    }

    fn mouse_move(&mut self, x: f32, y: f32) {
        if let Some(slider) = self.dragging {
            if let Some(rect) = self.widget_rect(Id::Drag(slider)) {
                self.slide(slider, slider_at(rect, x));
            }
            return;
        }
        let hover = hit(&self.scene.widgets, x, y).and_then(|w| w.id);
        if hover != self.hover {
            self.hover = hover;
            // SAFETY: kendi penceremiz.
            unsafe { InvalidateRect(self.window, std::ptr::null(), 0) };
        }
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.window,
            dwHoverTime: 0,
        };
        // SAFETY: yapı boyutu doğru.
        unsafe { TrackMouseEvent(&mut track) };
    }

    fn mouse_down(&mut self, x: f32, y: f32) {
        self.focus = None;
        self.pressed = hit(&self.scene.widgets, x, y).and_then(|w| w.id);
        // SAFETY: kendi penceremiz; bırakma pencere dışında da gelsin.
        unsafe { SetCapture(self.window) };
        if let Some(Id::Drag(slider)) = self.pressed {
            self.commit();
            self.dragging = Some(slider);
            self.mouse_move(x, y);
        }
    }

    fn mouse_up(&mut self, x: f32, y: f32) {
        // SAFETY: yakalama yoksa etkisizdir.
        unsafe { ReleaseCapture() };
        if self.dragging.take().is_some() {
            self.persist();
            self.refresh();
            return;
        }
        let released = hit(&self.scene.widgets, x, y).and_then(|w| w.id);
        let pressed = self.pressed.take();
        if self.view.menu.is_some() && !matches!(released, Some(Id::Choice(_))) {
            self.view.menu = None;
            self.refresh();
        } else if let Some(id) = released
            && pressed == Some(id)
        {
            self.activate(id);
        } else {
            self.commit();
            self.refresh();
        }
    }

    /// Yakalama bırakma gelmeden alındı (kilit ekranı vb.): sürükleme biter.
    /// Kendi `ReleaseCapture` çağrımızdaki bildirim meşgulken gelir, yok sayılır.
    fn capture_lost(&mut self) {
        self.pressed = None;
        if self.dragging.take().is_some() {
            self.persist();
            self.refresh();
        }
    }

    fn move_focus(&mut self, back: bool) {
        self.commit();
        self.focus = focus_next(&self.scene.widgets, self.focus, back);
        if let Some(Id::Input(field)) = self.focus {
            self.refresh();
            self.edit(field);
        }
        self.refresh();
    }

    fn key_down(&mut self, vk: u16, repeat: bool) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
        };
        // Yakalama sırasında tuşlar kancadan gelir.
        if self.app.capture().is_some() {
            return;
        }
        match vk {
            VK_TAB => {
                // SAFETY: yalnızca tuş durumu okur.
                let back = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
                self.move_focus(back);
            }
            VK_ESCAPE => {
                if let Some(menu) = self.view.menu.take()
                    && self.focus.is_some()
                {
                    self.focus = Some(Id::Open(menu));
                }
                self.commit();
                self.refresh();
            }
            VK_RETURN if self.view.editing.is_some() => {
                self.commit();
                self.refresh();
            }
            VK_RETURN | VK_SPACE => self.armed.down(vk, repeat),
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                let forward = vk == VK_RIGHT || vk == VK_DOWN;
                match self.focus {
                    Some(Id::Drag(slider)) => {
                        if let Some(rect) = self.widget_rect(Id::Drag(slider)) {
                            let now = self.scene.widgets.iter().find_map(|w| match w.kind {
                                Kind::Slider(v) if w.rect == rect => Some(v),
                                _ => None,
                            });
                            let step = if forward { 0.05 } else { -0.05 };
                            self.slide(slider, (now.unwrap_or(0.0) + step).clamp(0.0, 1.0));
                        }
                    }
                    Some(_) if self.view.editing.is_none() => self.move_focus(!forward),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn key_up(&mut self, vk: u16) {
        if self.armed.up(vk)
            && self.app.capture().is_none()
            && let Some(id) = self.focus
        {
            self.activate(id);
        }
    }

    fn input(&mut self, value: usize) {
        let mut point = POINT { x: 0, y: 0 };
        // SAFETY: `point` yazılabilir.
        let cursor = (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y));
        let input = hooks::decode(value);
        let capturing = self.app.capture().is_some();
        let editing = self.view.editing.as_ref().map(|e| e.0);
        // Penceremize yazılan tuş aynı anda kısayol sayılmasın; diğer kopyaya
        // yazılan da öyle.
        if let RawInput::Down(binding) = input {
            // SAFETY: yalnızca bir pencere tutamacı okur.
            let front = unsafe { GetForegroundWindow() };
            let ours = front == self.window;
            if !capturing && ours && (types_into_ui(binding) || goes_to_field(binding, editing)) {
                return;
            }
            if !ours && is_app_window(front) && types_into_ui(binding) {
                return;
            }
        }
        let outcome = self.app.input(input, cursor);
        if capturing || outcome != Outcome::default() {
            self.apply(outcome);
        } else {
            // Yakalama sonrası bırakma: izlenen tuşlar ve fare kancası küçülebilir.
            if let Some(hooks) = &self.hooks {
                hooks.set_mouse(self.app.needs_mouse_hook());
            }
            hooks::watch(false, self.app.watched());
        }
    }

    fn timer(&mut self, id: usize) {
        if id == SNOW_TIMER {
            let (w, h) = self.scene.size;
            self.snow.step(w, h);
            // SAFETY: kendi penceremiz.
            unsafe { InvalidateRect(self.window, std::ptr::null(), 0) };
        } else if self.app.running() {
            let stats = self.engine.stats();
            if stats.running {
                self.refresh();
            } else {
                let outcome = self.app.engine_stopped(stats.error);
                self.apply(outcome);
            }
        }
    }

    fn paint(&mut self) {
        let (w, h) = self.pixel_size();
        let s = self.settings();
        let frame = Frame {
            palette: palette(s.theme, s.accent),
            flakes: self.snow.flakes(),
            focus: self.focus,
            hover: self.hover,
        };
        self.renderer.draw(
            windows::Win32::Foundation::HWND(self.window),
            (w as u32, h as u32),
            self.dpi as f32,
            &self.scene,
            &frame,
        );
    }

    fn shut_down(mut self) {
        self.engine.stop();
        self.finish_session();
    }
}

/// Motoru ve kancaları durdurur; `drop` tıklama iş parçacığını bekler.
fn shut_down() {
    let ui = UI.with(|slot| slot.try_borrow_mut().ok().and_then(|mut ui| ui.take()));
    if let Some(ui) = ui {
        ui.shut_down();
    }
}

/// Pencerenin sürüklenebilir başlığı.
fn hit_test(window: HWND, lparam: LPARAM) -> LRESULT {
    let mut point = POINT {
        x: i32::from(lparam as u16 as i16),
        y: i32::from((lparam >> 16) as u16 as i16),
    };
    // SAFETY: kendi penceremiz, yazılabilir nokta.
    unsafe { ScreenToClient(window, &mut point) };
    let mut caption = false;
    with_ui(|ui| {
        let scale = 96.0 / ui.dpi as f32;
        let (x, y) = (point.x as f32 * scale, point.y as f32 * scale);
        caption = y < TITLE_HEIGHT && hit(&ui.scene.widgets, x, y).is_none();
    });
    (if caption { HTCAPTION } else { HTCLIENT }) as LRESULT
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let point = |ui: &Ui| {
        let scale = 96.0 / ui.dpi as f32;
        (
            f32::from(lparam as u16 as i16) * scale,
            f32::from((lparam >> 16) as u16 as i16) * scale,
        )
    };
    match message {
        WM_PAINT => {
            // SAFETY: standart BeginPaint/EndPaint çifti.
            unsafe {
                let mut paint: PAINTSTRUCT = std::mem::zeroed();
                BeginPaint(window, &mut paint);
                with_ui(Ui::paint);
                EndPaint(window, &paint);
            }
        }
        WM_ERASEBKGND => return 1,
        WM_NCHITTEST => return hit_test(window, lparam),
        WM_MOUSEMOVE => {
            with_ui(|ui| {
                let (x, y) = point(ui);
                ui.mouse_move(x, y);
            });
        }
        WM_LBUTTONDOWN => {
            with_ui(|ui| {
                let (x, y) = point(ui);
                ui.mouse_down(x, y);
            });
        }
        WM_LBUTTONUP => {
            with_ui(|ui| {
                let (x, y) = point(ui);
                ui.mouse_up(x, y);
            });
        }
        WM_MOUSELEAVE => {
            with_ui(|ui| {
                if ui.hover.take().is_some() {
                    ui.refresh();
                }
            });
        }
        WM_SETCURSOR => {
            let mut hand = false;
            with_ui(|ui| hand = ui.hover.is_some());
            if hand && (lparam & 0xFFFF) as u32 == HTCLIENT {
                // SAFETY: sistem imleci.
                unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_HAND)) };
                return 1;
            }
            // SAFETY: varsayılan işlem.
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_KEYDOWN => {
            let repeat = lparam & (1 << 30) != 0;
            with_ui(|ui| ui.key_down(wparam as u16, repeat));
        }
        WM_KEYUP => {
            with_ui(|ui| ui.key_up(wparam as u16));
        }
        WM_CAPTURECHANGED => {
            with_ui(Ui::capture_lost);
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wparam as u32) {
                with_ui(|ui| ui.typed(c));
            }
        }
        WM_PEER => {
            with_ui(Ui::peer_changed);
        }
        WM_UPDATE => {
            with_ui(Ui::update_fetched);
        }
        WM_INPUT_EVENT => {
            with_ui(|ui| ui.input(wparam));
        }
        WM_TIMER => {
            with_ui(|ui| ui.timer(wparam));
        }
        WM_ACTIVATE => {
            let inactive = wparam & 0xFFFF == 0;
            with_ui(|ui| {
                if inactive && ui.app.focus_lost() {
                    ui.apply(Outcome::default());
                }
                ui.update_snow();
                // Diğer kopyanın tuşu bu arada değişmiş olabilir.
                ui.check_shared_key();
            });
        }
        WM_SIZE => {
            with_ui(Ui::resized);
        }
        WM_DPICHANGED => {
            // SAFETY: bu mesajda `lparam` önerilen pencere dikdörtgenidir.
            let rect = unsafe { *(lparam as *const RECT) };
            let mut size = (rect.right - rect.left, rect.bottom - rect.top);
            with_ui(|ui| {
                ui.dpi = usable_dpi(window, (wparam & 0xFFFF) as u32);
                ui.renderer.discard();
                size = ui.pixel_size();
            });
            // SAFETY: kendi penceremiz.
            unsafe {
                SetWindowPos(
                    window,
                    std::ptr::null_mut(),
                    rect.left,
                    rect.top,
                    size.0,
                    size.1,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            with_ui(|ui| {
                ui.update_indicator();
                ui.refresh();
            });
        }
        // Tek başına Alt ya da F10 görünmez bir menüye girip sonraki tuşu yutardı.
        // Alt+Boşluk (`lparam` dolu) pencere menüsünü açmayı sürdürür.
        WM_SYSCOMMAND if wparam & 0xFFF0 == SC_KEYMENU as usize && lparam == 0 => {}
        WM_CLOSE => {
            // Pencere gizlenmeden dur: son tıklama alttaki pencereye gitmesin.
            shut_down();
            // SAFETY: kendi penceremiz.
            unsafe { DestroyWindow(window) };
        }
        WM_ENDSESSION if wparam != 0 => shut_down(),
        // SAFETY: standart kapanış.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        // SAFETY: işlenmeyen mesajlar varsayılana gider.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

fn create_window() -> std::io::Result<HWND> {
    let class = wide("UMTClickerWindow");
    let title = wide("UMTClicker");
    // SAFETY: sınıf bilgisi ve dizgeler geçerli; sonuçlar kontrol ediliyor.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let definition = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: LoadIconW(instance, 1 as _),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        if RegisterClassW(&definition) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if window.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        Ok(window)
    }
}

fn settings_path() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let exe_dir = exe
        .parent()
        .ok_or_else(|| std::io::Error::other("exe has no parent"))?;
    let app_data = std::env::var_os("APPDATA").map_or_else(|| exe_dir.to_path_buf(), PathBuf::from);
    Ok(paths::settings_file(exe_dir, &app_data))
}

/// İlk kopyanın ayarı; kurulumdaki seçimler de ona uygulanır.
fn first_settings(path: &Path) -> std::io::Result<(Settings, bool)> {
    let exe = std::env::current_exe()?;
    Ok(match exe.parent().and_then(paths::seed_file) {
        Some(seed) => load_or_seed(path, &seed),
        None => load(path),
    })
}

fn init(slot: Slot) -> std::io::Result<HWND> {
    let base = settings_path()?;
    let path = slot.file(&base, ".ini");
    let stats_path = slot.file(&base, "-stats.txt");
    // Güncelleme denetimi ortaktır: günde bir kez, iki kopya için tek dosya.
    let updates_path = base.with_file_name("UMTClicker-update.txt");
    let (settings, recovered) = match slot {
        Slot::First => first_settings(&path)?,
        Slot::Second if path.exists() => first_settings(&path)?,
        Slot::Second => (instance::second_defaults(first_settings(&base)?.0), false),
    };
    let settings_locked = locked(&path);
    let stats = Stats::load(&stats_path);
    let engine = Engine::new()?;
    let renderer = Renderer::new().map_err(|e| std::io::Error::other(e.to_string()))?;
    let window = create_window()?;
    let mut app = App::new(settings, recovered);
    let hooks = hooks::install(window, WM_INPUT_EVENT).ok();
    if hooks.is_none() {
        app.block();
    }
    let mut ui = Ui {
        window,
        app,
        engine,
        hooks,
        renderer,
        view: View {
            range: 30,
            second: slot == Slot::Second,
            ..View::default()
        },
        scene: Scene {
            size: view::MAIN_SIZE,
            widgets: Vec::new(),
        },
        path,
        other_path: slot.other().file(&base, ".ini"),
        stats_partial: stats.is_err(),
        stats: stats.unwrap_or_default(),
        settings_locked,
        stats_path,
        started: None,
        snow: Snow::default(),
        sounds: Sounds::new(settings.volume),
        indicator: Indicator::default(),
        // SAFETY: yeni oluşturulan pencere.
        dpi: usable_dpi(window, unsafe { GetDpiForWindow(window) }),
        focus: None,
        hover: None,
        pressed: None,
        dragging: None,
        fresh: false,
        save_failed: false,
        armed: KeyArm::default(),
        updates: UpdateState::load(&updates_path),
        updates_path,
        check: Check::default(),
    };
    ui.engine.configure(&ui.app.engine_config());
    if slot == Slot::Second {
        let title = wide("UMTClicker 2");
        // SAFETY: kendi penceremiz, sıfır sonlu dizge.
        unsafe { SetWindowTextW(window, title.as_ptr()) };
    }
    // Ekranın ortasında aç.
    let (w, h) = ui.pixel_size();
    let work = work_area(window);
    // SAFETY: kendi penceremiz.
    unsafe {
        SetWindowPos(
            window,
            std::ptr::null_mut(),
            work.left + (work.right - work.left - w) / 2,
            work.top + (work.bottom - work.top - h) / 3,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    ui.update_pin();
    ui.apply(Outcome::default());
    ui.update_snow();
    // İkinci kopyanın tuşlarını birincisi de görebilsin.
    if slot == Slot::Second && !ui.path.exists() {
        ui.persist();
        ui.refresh();
    }
    ui.check_shared_key();
    // Kendiliğinden denetimi yalnızca ilk kopya yapar; sonuç dosyası ortaktır.
    if slot == Slot::First && settings.check_updates && ui.updates.checked_day != today() {
        ui.check_update();
    }
    UI.with(|slot| *slot.borrow_mut() = Some(ui));
    Ok(window)
}

fn is_app_window(window: HWND) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: arabellek yazılabilir, uzunluğu doğru veriliyor.
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..length.max(0) as usize]) == "UMTClickerWindow"
}

fn other_copy(own: HWND) -> Option<HWND> {
    let class = wide("UMTClickerWindow");
    let mut window: HWND = std::ptr::null_mut();
    loop {
        // SAFETY: sıfır sonlu sınıf adı; önceki tutamaçtan sonrakini arar.
        window = unsafe {
            FindWindowExW(
                std::ptr::null_mut(),
                window,
                class.as_ptr(),
                std::ptr::null(),
            )
        };
        if window.is_null() {
            return None;
        }
        if window != own {
            return Some(window);
        }
    }
}

/// Alıcı yalnızca uyarıyı yeniden hesaplar; kaydetmediği için döngü olmaz.
fn notify_other_copy(own: HWND) {
    if let Some(other) = other_copy(own) {
        // SAFETY: pencere kapanmışsa çağrı yalnızca başarısız olur.
        unsafe { PostMessageW(other, WM_PEER, 0, 0) };
    }
}

fn show_existing() {
    let class = wide("UMTClickerWindow");
    // SAFETY: sıfır sonlu sınıf adı; pencere yoksa çağrılar atlanır.
    unsafe {
        let window = FindWindowW(class.as_ptr(), std::ptr::null());
        if !window.is_null() {
            ShowWindow(window, SW_RESTORE);
            SetForegroundWindow(window);
        }
    }
}

pub fn run() -> std::io::Result<()> {
    // Çalışırken yüklenen DLL'ler de yalnızca System32'den gelsin.
    // SAFETY: yalnızca bu sürecin arama yolunu daraltır.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let Some(slot) = instance::claim() else {
        show_existing();
        return Ok(());
    };
    let window = init(slot)?;
    // SAFETY: standart mesaj döngüsü.
    unsafe {
        ShowWindow(window, SW_SHOW);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    shut_down();
    // Pencere artık yok; diğer kopyadaki uyarı kalkabilir.
    notify_other_copy(std::ptr::null_mut());
    Ok(())
}
