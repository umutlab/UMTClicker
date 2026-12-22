//! Durum → ekrandaki öğeler. Saf; çizim ve girdi aynı listeyi kullanır.
use crate::logic::{CaptureTarget, Notice};
use crate::theme::ACCENTS;
use crate::widgets::{Align, Field, Icon, Id, Kind, Menu, Page, Rect, Size, Slider, Tone, Widget};
use ac_core::settings::{
    Binding, Button, Corner, Lang, Mode, Position, Settings, SettingsError, Theme, Unit,
};
use ac_core::stats::Stats;
use ac_core::update::Release;

pub const MAIN_SIZE: (f32, f32) = (740.0, 224.0);
pub const SETTINGS_SIZE: (f32, f32) = (740.0, 620.0);
/// Bu yüksekliğin üstü, öğe olmayan yerlerden pencereyi sürükler.
pub const TITLE_HEIGHT: f32 = 44.0;

/// Ayarlar sayfası çalışma alanına sığmıyorsa ölçeği düşürür; yoksa alttaki
/// düğmeler ekranın dışında kalırdı.
pub fn fit_dpi(dpi: u32, work: (i32, i32)) -> u32 {
    let most = |pixels: i32, units: f32| (pixels as f32 * 96.0 / units) as u32;
    let fits = most(work.0, SETTINGS_SIZE.0).min(most(work.1, SETTINGS_SIZE.1));
    // Çalışma alanı okunamadıysa Windows'un ölçeği kullanılır.
    if fits == 0 { dpi } else { dpi.min(fits) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Clicker,
    Settings,
}

/// Ayar dışı ekran durumu.
#[derive(Debug, Default)]
pub struct View {
    pub tab: Tab,
    pub page: Page,
    pub menu: Option<Menu>,
    /// Düzenlenen kutu ve içindeki metin.
    pub editing: Option<(Field, String)>,
    pub field_error: Option<String>,
    pub range: u32,
    /// İkinci kopya; başlıkta belirtilir.
    pub second: bool,
    /// Açık olan diğer kopya aynı tuşla başlıyor.
    pub shared_key: bool,
}

/// Son sürüm denetiminin durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Check {
    #[default]
    Idle,
    Busy,
    Done,
    Failed,
}

pub struct Model<'a> {
    pub settings: Settings,
    pub view: &'a View,
    pub running: bool,
    pub sent: u64,
    pub measured: f64,
    pub capture: Option<CaptureTarget>,
    pub notice: Option<Notice>,
    pub save_failed: bool,
    pub stats: &'a Stats,
    pub today: u32,
    /// Atlanmamış, daha yeni sürüm.
    pub release: Option<&'a Release>,
    pub check: Check,
}

pub struct Scene {
    pub size: (f32, f32),
    pub widgets: Vec<Widget>,
}

pub fn pick(lang: Lang, tr: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Tr => tr,
        Lang::En => en,
    }
}

/// İki basamağa yuvarlar; Türkçede ondalık ayırıcı virgüldür.
pub fn number(value: f64, lang: Lang) -> String {
    let text = ((value * 100.0).round() / 100.0).to_string();
    match lang {
        Lang::Tr => text.replace('.', ","),
        Lang::En => text,
    }
}

/// Kutudaki hız: seçili birime çevrilmiş.
pub fn rate_text(s: &Settings) -> String {
    let factor = if s.unit == Unit::Minute { 60.0 } else { 1.0 };
    number(s.cps * factor, s.lang)
}

pub fn menu_items(menu: Menu, lang: Lang) -> [&'static str; 2] {
    match menu {
        Menu::Unit => [
            pick(lang, "Saniye", "Second"),
            pick(lang, "Dakika", "Minute"),
        ],
        Menu::Mode => [
            pick(lang, "Aç/kapa", "Toggle"),
            pick(lang, "Basılı tut", "Hold"),
        ],
        Menu::Position => [pick(lang, "İmleç", "Cursor"), pick(lang, "Sabit", "Fixed")],
    }
}

pub fn menu_selected(menu: Menu, s: &Settings) -> u8 {
    u8::from(match menu {
        Menu::Unit => s.unit == Unit::Minute,
        Menu::Mode => s.mode == Mode::Hold,
        Menu::Position => s.position != Position::Cursor,
    })
}

pub fn key_name(binding: Binding, lang: Lang, system: impl Fn(u16) -> String) -> String {
    match binding {
        Binding::Middle => pick(lang, "Orta tuş", "Middle button").into(),
        Binding::X1 => format!("{} 1", pick(lang, "Yan tuş", "Side button")),
        Binding::X2 => format!("{} 2", pick(lang, "Yan tuş", "Side button")),
        Binding::Key(vk) => match vk {
            0x70..=0x87 => format!("F{}", vk - 0x6F),
            0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
            0x60..=0x69 => format!("Num {}", vk - 0x60),
            _ => system(vk),
        },
    }
}

fn notice_text(notice: Notice, lang: Lang) -> String {
    let p = |tr, en| pick(lang, tr, en).to_string();
    match notice {
        Notice::Recovered => p(
            "Ayar dosyasının okunamayan kısmı varsayılana döndü.",
            "Unreadable parts of the settings file were reset to defaults.",
        ),
        Notice::HooksFailed => p(
            "Kısayollar kurulamadı, başlatma kapalı.",
            "Hotkeys could not be installed; starting is disabled.",
        ),
        Notice::Rejected(SettingsError::KeyConflictsButton) => p(
            "Orta tuş hem tıklanan tuş hem kısayol olamaz.",
            "Middle button cannot be both clicked and used as a hotkey.",
        ),
        Notice::Rejected(SettingsError::ReservedKey) => {
            p("Bu tuş kullanılamaz.", "This key cannot be used.")
        }
        Notice::Rejected(SettingsError::SameBinding) => p(
            "Kısayol ile basılı tutma tuşu aynı olamaz.",
            "Hotkey and hold key must differ.",
        ),
        Notice::Rejected(SettingsError::Cps) => p("Geçersiz hız.", "Invalid speed."),
        Notice::SendFailed(code) => format!(
            "{} {code}",
            pick(
                lang,
                "Tıklama gönderilemedi, Windows hatası",
                "Click could not be sent, Windows error"
            )
        ),
    }
}

/// Öğe listesini kuran yardımcı.
struct Build {
    widgets: Vec<Widget>,
}

impl Build {
    fn add(&mut self, id: Option<Id>, rect: Rect, kind: Kind) {
        self.widgets.push(Widget { id, rect, kind });
    }

    fn card(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.add(None, Rect::new(x, y, w, h), Kind::Card);
    }

    fn styled(
        &mut self,
        rect: Rect,
        text: impl Into<String>,
        size: Size,
        tone: Tone,
        align: Align,
    ) {
        let text = text.into();
        self.add(
            None,
            rect,
            Kind::Text {
                text,
                size,
                tone,
                align,
            },
        );
    }

    fn text(&mut self, rect: Rect, text: impl Into<String>) {
        self.styled(rect, text, Size::Body, Tone::Normal, Align::Left);
    }

    fn muted(&mut self, rect: Rect, text: impl Into<String>) {
        self.styled(rect, text, Size::Small, Tone::Muted, Align::Left);
    }

    fn segment(&mut self, id: Id, rect: Rect, text: &str, selected: bool) {
        let text = text.into();
        self.add(Some(id), rect, Kind::Segment { text, selected });
    }

    fn button(&mut self, id: Id, rect: Rect, text: impl Into<String>, primary: bool) {
        let text = text.into();
        self.add(Some(id), rect, Kind::Button { text, primary });
    }

    fn toggle(&mut self, id: Id, x: f32, y: f32, on: bool) {
        self.add(Some(id), Rect::new(x, y, 44.0, 24.0), Kind::Toggle(on));
    }

    fn slider(&mut self, slider: Slider, rect: Rect, value: f32) {
        self.add(Some(Id::Drag(slider)), rect, Kind::Slider(value));
    }

    fn input(&mut self, view: &View, field: Field, rect: Rect, value: String) {
        let (text, editing) = match &view.editing {
            Some((f, typed)) if *f == field => (typed.clone(), true),
            _ => (value, false),
        };
        self.add(Some(Id::Input(field)), rect, Kind::Input { text, editing });
    }
}

/// Sürgü aralıkları: (en az, en çok).
pub fn slider_range(slider: Slider) -> (f32, f32) {
    match slider {
        Slider::SnowAmount => (10.0, 200.0),
        Slider::IndicatorSize => (16.0, 96.0),
        Slider::Volume => (0.0, 100.0),
    }
}

fn fraction(slider: Slider, value: f32) -> f32 {
    let (min, max) = slider_range(slider);
    (value - min) / (max - min)
}

pub fn scene(m: &Model<'_>, system_key: &dyn Fn(u16) -> String) -> Scene {
    let mut b = Build {
        widgets: Vec::with_capacity(64),
    };
    title_bar(&mut b, m);
    let size = match m.view.tab {
        Tab::Clicker => {
            clicker(&mut b, m, system_key);
            MAIN_SIZE
        }
        Tab::Settings => {
            settings_page(&mut b, m, system_key);
            SETTINGS_SIZE
        }
    };
    if let Some(menu) = m.view.menu {
        open_menu(&mut b, m, menu);
    }
    Scene {
        size,
        widgets: b.widgets,
    }
}

fn title_bar(b: &mut Build, m: &Model<'_>) {
    let tab = m.view.tab;
    let icon = |icon, active| Kind::Icon { icon, active };
    let settings = tab == Tab::Settings;
    b.add(
        Some(Id::TabSettings),
        Rect::new(8.0, 6.0, 32.0, 32.0),
        icon(Icon::Gear, settings),
    );
    b.add(
        Some(Id::TabClicker),
        Rect::new(46.0, 6.0, 32.0, 32.0),
        icon(Icon::Mouse, !settings),
    );
    b.styled(
        Rect::new(220.0, 6.0, 300.0, 32.0),
        if m.view.second {
            "UMTClicker 2"
        } else {
            "UMTClicker"
        },
        Size::Title,
        Tone::Normal,
        Align::Center,
    );
    for (id, x, kind) in [
        (Id::Pin, 624.0, icon(Icon::Pin, m.settings.pinned)),
        (Id::Minimize, 662.0, icon(Icon::Minimize, false)),
        (Id::Close, 700.0, icon(Icon::Close, false)),
    ] {
        b.add(Some(id), Rect::new(x, 6.0, 32.0, 32.0), kind);
    }
    b.add(None, Rect::new(0.0, TITLE_HEIGHT, 740.0, 2.0), Kind::Line);
}

/// Yakalama yönergesi, alan hatası ya da uyarı; yoksa boş.
fn alert(m: &Model<'_>) -> (String, Tone) {
    let lang = m.settings.lang;
    let p = |tr, en| pick(lang, tr, en).to_string();
    let capture = match m.capture {
        Some(CaptureTarget::Point) if m.settings.mode == Mode::Hold => Some(p(
            "İmleci hedefe götürüp basılı tutma tuşuna basın (Esc: vazgeç).",
            "Move the cursor to the target and press the hold key (Esc: cancel).",
        )),
        Some(CaptureTarget::Point) => Some(p(
            "İmleci hedefe götürüp kısayola basın (Esc: vazgeç).",
            "Move the cursor to the target and press the hotkey (Esc: cancel).",
        )),
        Some(_) => Some(p(
            "Bir tuşa ya da yan fare tuşuna basın (Esc: vazgeç).",
            "Press a key or a side mouse button (Esc: cancel).",
        )),
        None => None,
    };
    if let Some(text) = capture {
        return (text, Tone::Accent);
    }
    if let Some(error) = &m.view.field_error {
        return (error.clone(), Tone::Danger);
    }
    if let Some(notice) = m.notice {
        return (notice_text(notice, lang), Tone::Danger);
    }
    if m.save_failed {
        return (
            p("Ayarlar kaydedilemedi.", "Settings could not be saved."),
            Tone::Danger,
        );
    }
    if m.view.shared_key {
        return (
            p(
                "Diğer UMTClicker kopyası da bu tuşu kullanıyor.",
                "The other UMTClicker copy uses this key too.",
            ),
            Tone::Danger,
        );
    }
    (String::new(), Tone::Muted)
}

fn clicker(b: &mut Build, m: &Model<'_>, system_key: &dyn Fn(u16) -> String) {
    let s = &m.settings;
    let lang = s.lang;
    let p = |tr, en| pick(lang, tr, en);

    b.card(24.0, 62.0, 372.0, 42.0);
    b.input(
        m.view,
        Field::Rate,
        Rect::new(30.0, 68.0, 90.0, 30.0),
        rate_text(s),
    );
    b.styled(
        Rect::new(128.0, 68.0, 84.0, 30.0),
        p("tıklama /", "clicks per"),
        Size::Body,
        Tone::Muted,
        Align::Center,
    );
    let unit = menu_items(Menu::Unit, lang)[usize::from(menu_selected(Menu::Unit, s))];
    b.add(
        Some(Id::Open(Menu::Unit)),
        Rect::new(220.0, 68.0, 170.0, 30.0),
        Kind::Dropdown(unit.into()),
    );

    b.card(408.0, 62.0, 308.0, 42.0);
    let hold = s.mode == Mode::Hold;
    let (id, binding) = if hold {
        (Id::CaptureHold, s.hold_key)
    } else {
        (Id::CaptureHotkey, s.hotkey)
    };
    let key = key_name(binding, lang, system_key);
    b.button(id, Rect::new(414.0, 68.0, 152.0, 30.0), key.clone(), false);
    let mode = menu_items(Menu::Mode, lang)[usize::from(hold)];
    b.add(
        Some(Id::Open(Menu::Mode)),
        Rect::new(572.0, 68.0, 138.0, 30.0),
        Kind::Dropdown(mode.into()),
    );

    b.card(24.0, 114.0, 372.0, 42.0);
    for (i, (button, label)) in [
        (Button::Left, p("Sol", "Left")),
        (Button::Middle, p("Orta", "Middle")),
        (Button::Right, p("Sağ", "Right")),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::new(30.0 + 68.0 * i as f32, 120.0, 64.0, 30.0);
        b.segment(Id::Mouse(button), rect, label, s.button == button);
    }
    let position = match s.position {
        Position::Fixed { x, y } => format!("{x}, {y}"),
        Position::Cursor => menu_items(Menu::Position, lang)[0].into(),
    };
    b.add(
        Some(Id::Open(Menu::Position)),
        Rect::new(242.0, 120.0, 148.0, 30.0),
        Kind::Dropdown(position),
    );

    b.card(408.0, 114.0, 308.0, 42.0);
    b.text(
        Rect::new(420.0, 120.0, 180.0, 30.0),
        p("Görev döngüsü", "Duty cycle"),
    );
    b.input(
        m.view,
        Field::Duty,
        Rect::new(608.0, 120.0, 70.0, 30.0),
        s.duty.to_string(),
    );
    b.text(Rect::new(686.0, 120.0, 22.0, 30.0), "%");

    let (text, tone) = alert(m);
    match m.release.filter(|_| s.check_updates && text.is_empty()) {
        Some(release) => b.button(
            Id::ShowUpdate,
            Rect::new(220.0, 160.0, 300.0, 22.0),
            format!(
                "{} {} · {}",
                p("Yeni sürüm", "New version"),
                release.tag,
                p("neler değişti?", "what changed?")
            ),
            false,
        ),
        None => b.styled(
            Rect::new(24.0, 162.0, 692.0, 20.0),
            text,
            Size::Small,
            tone,
            Align::Center,
        ),
    }

    b.add(None, Rect::new(0.0, 184.0, 740.0, 1.0), Kind::Line);
    b.add(
        None,
        Rect::new(24.0, 199.0, 10.0, 10.0),
        Kind::Dot(m.running),
    );
    let state = if m.running {
        p("Çalışıyor", "Running")
    } else {
        p("Durdu", "Stopped")
    };
    b.styled(
        Rect::new(42.0, 190.0, 120.0, 28.0),
        state,
        Size::Bold,
        if m.running { Tone::Accent } else { Tone::Muted },
        Align::Left,
    );
    let counters = format!(
        "{} CPS · {}: {}",
        number(m.measured, lang),
        p("tıklama", "clicks"),
        m.sent
    );
    b.styled(
        Rect::new(200.0, 190.0, 340.0, 28.0),
        counters,
        Size::Small,
        Tone::Muted,
        Align::Center,
    );
    let run = if hold {
        format!("{} {key}", p("Basılı tut:", "Hold:"))
    } else if m.running {
        format!("{} ({key})", p("Durdur", "Stop"))
    } else {
        format!("{} ({key})", p("Başlat", "Start"))
    };
    let rect = Rect::new(556.0, 190.0, 160.0, 28.0);
    if hold {
        // Basılı tut kipinde düğmeyle başlatılamaz.
        b.styled(rect, run, Size::Small, Tone::Muted, Align::Right);
    } else {
        b.button(Id::Run, rect, run, true);
    }
}

fn settings_page(b: &mut Build, m: &Model<'_>, system_key: &dyn Fn(u16) -> String) {
    let lang = m.settings.lang;
    let p = |tr, en| pick(lang, tr, en);
    for (i, (page, label)) in [
        (Page::General, p("Genel", "General")),
        (Page::Appearance, p("Görünüm", "Appearance")),
        (Page::Indicator, p("Gösterge", "Indicator")),
        (Page::Sounds, p("Sesler", "Sounds")),
        (Page::Keys, p("Kısayollar", "Keybinds")),
        (Page::Update, p("Güncelleme", "Updates")),
    ]
    .into_iter()
    .enumerate()
    {
        let text = label.to_string();
        let selected = m.view.page == page;
        b.add(
            Some(Id::Nav(page)),
            Rect::new(12.0, 60.0 + 40.0 * i as f32, 152.0, 34.0),
            Kind::Nav { text, selected },
        );
    }
    b.add(None, Rect::new(176.0, 46.0, 1.0, 574.0), Kind::Line);
    match m.view.page {
        Page::General => general(b, m),
        Page::Appearance => appearance(b, m),
        Page::Indicator => indicator(b, m),
        Page::Sounds => sounds(b, m),
        Page::Keys => keys(b, m, system_key),
        Page::Update => updates(b, m),
    }
    let (text, tone) = alert(m);
    b.styled(
        Rect::new(192.0, 588.0, 524.0, 20.0),
        text,
        Size::Small,
        tone,
        Align::Center,
    );
}

fn duration(millis: u64) -> String {
    let secs = millis / 1000;
    match (secs / 3600, secs / 60 % 60, secs % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s}s"),
        (h, m, _) => format!("{h}h {m}m"),
    }
}

fn general(b: &mut Build, m: &Model<'_>) {
    let lang = m.settings.lang;
    let p = |tr, en| pick(lang, tr, en);
    b.card(192.0, 60.0, 524.0, 58.0);
    b.styled(
        Rect::new(210.0, 74.0, 250.0, 30.0),
        format!("{} v{}", p("Sürüm", "Version"), env!("CARGO_PKG_VERSION")),
        Size::Bold,
        Tone::Normal,
        Align::Left,
    );
    for (i, (value, label)) in [(Lang::Tr, "Türkçe"), (Lang::En, "English")]
        .into_iter()
        .enumerate()
    {
        let rect = Rect::new(522.0 + 90.0 * i as f32, 74.0, 86.0, 30.0);
        b.segment(Id::Language(value), rect, label, lang == value);
    }

    b.card(192.0, 128.0, 524.0, 450.0);
    b.styled(
        Rect::new(210.0, 142.0, 200.0, 30.0),
        p("Kullanım", "Usage"),
        Size::Title,
        Tone::Normal,
        Align::Left,
    );
    let range = m.view.range.max(7);
    for (i, days) in [7u32, 30, 90].into_iter().enumerate() {
        let rect = Rect::new(546.0 + 52.0 * i as f32, 142.0, 48.0, 28.0);
        let label = format!("{days}{}", p("g", "d"));
        b.segment(Id::Range(days), rect, &label, range == days);
    }
    let totals = m.stats.totals(m.today, range);
    for (i, (label, value)) in [
        (
            p("Toplam tıklama", "Total clicks"),
            totals.clicks.to_string(),
        ),
        (
            p("Tıklama süresi", "Clicking time"),
            duration(totals.millis),
        ),
        (p("Oturum", "Sessions"), totals.sessions.to_string()),
        (
            p("Ortalama hız (CPS)", "Average speed (CPS)"),
            number(totals.average_cps(), lang),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 210.0 + 250.0 * (i % 2) as f32;
        let y = 188.0 + 64.0 * (i / 2) as f32;
        b.muted(Rect::new(x, y, 230.0, 18.0), label);
        b.styled(
            Rect::new(x, y + 20.0, 230.0, 30.0),
            value,
            Size::Big,
            Tone::Normal,
            Align::Left,
        );
    }
    b.muted(
        Rect::new(210.0, 322.0, 300.0, 18.0),
        p("Günlük tıklama", "Daily clicks"),
    );
    let series = m.stats.series(m.today, range);
    let peak = series.iter().copied().max().unwrap_or(0).max(1);
    let bars = series.iter().map(|&v| v as f32 / peak as f32).collect();
    b.add(
        None,
        Rect::new(210.0, 346.0, 488.0, 190.0),
        Kind::Bars(bars),
    );
    b.muted(
        Rect::new(210.0, 542.0, 488.0, 18.0),
        p(
            "Veriler yalnızca bu bilgisayarda tutulur.",
            "Data stays on this computer.",
        ),
    );
}

/// Başlıklı satır; sağ tarafa denetim konur.
fn row(b: &mut Build, y: f32, title: &str, detail: &str) {
    b.text(Rect::new(210.0, y, 250.0, 22.0), title);
    b.muted(Rect::new(210.0, y + 22.0, 290.0, 18.0), detail);
}

fn appearance(b: &mut Build, m: &Model<'_>) {
    let s = &m.settings;
    let p = |tr, en| pick(s.lang, tr, en);
    b.card(192.0, 60.0, 524.0, 190.0);
    row(
        b,
        74.0,
        p("Tema", "Theme"),
        p("Koyu ya da açık", "Dark or light"),
    );
    for (i, (theme, label)) in [
        (Theme::Dark, p("Koyu", "Dark")),
        (Theme::Light, p("Açık", "Light")),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::new(542.0 + 80.0 * i as f32, 78.0, 76.0, 30.0);
        b.segment(Id::SetTheme(theme), rect, label, s.theme == theme);
    }
    row(
        b,
        132.0,
        p("Vurgu rengi", "Accent color"),
        p(
            "Anahtar, sürgü ve etkin sekme rengi",
            "Toggles, sliders and tabs",
        ),
    );
    for (i, color) in ACCENTS.into_iter().enumerate() {
        b.add(
            Some(Id::Accent(color)),
            Rect::new(210.0 + 40.0 * i as f32, 192.0, 30.0, 30.0),
            Kind::Swatch {
                color,
                selected: s.accent == color,
            },
        );
    }
    b.text(Rect::new(520.0, 192.0, 20.0, 30.0), "#");
    b.input(
        m.view,
        Field::Hex,
        Rect::new(542.0, 192.0, 156.0, 30.0),
        format!("{:06X}", s.accent),
    );

    b.card(192.0, 260.0, 524.0, 200.0);
    row(
        b,
        274.0,
        p("Kar", "Snow"),
        p("Panellerin arkasında yağar", "Falls behind the panels"),
    );
    b.toggle(Id::Snow, 654.0, 280.0, s.snow);
    row(b, 332.0, p("Kar miktarı", "Snow amount"), "");
    b.slider(
        Slider::SnowAmount,
        Rect::new(430.0, 332.0, 210.0, 24.0),
        fraction(Slider::SnowAmount, f32::from(s.snow_amount)),
    );
    b.text(
        Rect::new(656.0, 332.0, 48.0, 24.0),
        s.snow_amount.to_string(),
    );
    row(
        b,
        386.0,
        p("Odak yokken duraklat", "Pause when unfocused"),
        p("İşlemci kullanımını azaltır", "Saves CPU"),
    );
    b.toggle(Id::SnowPause, 654.0, 392.0, s.snow_pause);
}

fn indicator(b: &mut Build, m: &Model<'_>) {
    let s = &m.settings;
    let p = |tr, en| pick(s.lang, tr, en);
    b.card(192.0, 60.0, 524.0, 220.0);
    row(
        b,
        74.0,
        p("Göstergeyi göster", "Show indicator"),
        p(
            "Tıklarken ekran köşesinde bir nokta",
            "A dot in a screen corner while clicking",
        ),
    );
    b.toggle(Id::Indicator, 654.0, 80.0, s.indicator);
    row(b, 132.0, p("Köşe", "Corner"), "");
    for (i, (corner, label)) in [
        (Corner::TopLeft, p("Sol üst", "Top left")),
        (Corner::TopRight, p("Sağ üst", "Top right")),
        (Corner::BottomLeft, p("Sol alt", "Bottom left")),
        (Corner::BottomRight, p("Sağ alt", "Bottom right")),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::new(210.0 + 124.0 * i as f32, 164.0, 118.0, 30.0);
        b.segment(Id::SetCorner(corner), rect, label, s.corner == corner);
    }
    row(b, 218.0, p("Boyut", "Size"), "");
    b.slider(
        Slider::IndicatorSize,
        Rect::new(430.0, 218.0, 210.0, 24.0),
        fraction(Slider::IndicatorSize, f32::from(s.indicator_size)),
    );
    b.text(
        Rect::new(656.0, 218.0, 48.0, 24.0),
        s.indicator_size.to_string(),
    );
}

fn sounds(b: &mut Build, m: &Model<'_>) {
    let s = &m.settings;
    let p = |tr, en| pick(s.lang, tr, en);
    b.card(192.0, 60.0, 524.0, 180.0);
    row(
        b,
        74.0,
        p("Sesler", "Sounds"),
        p(
            "Başlarken ve dururken kısa ses",
            "A short tone on start and stop",
        ),
    );
    b.toggle(Id::Sound, 654.0, 80.0, s.sound);
    row(b, 132.0, p("Ses düzeyi", "Volume"), "");
    b.slider(
        Slider::Volume,
        Rect::new(430.0, 132.0, 210.0, 24.0),
        fraction(Slider::Volume, f32::from(s.volume)),
    );
    b.text(
        Rect::new(656.0, 132.0, 48.0, 24.0),
        format!("{}%", s.volume),
    );
    b.button(
        Id::TestStart,
        Rect::new(210.0, 188.0, 160.0, 32.0),
        p("Başlama sesini dinle", "Play start tone"),
        false,
    );
    b.button(
        Id::TestStop,
        Rect::new(380.0, 188.0, 160.0, 32.0),
        p("Durma sesini dinle", "Play stop tone"),
        false,
    );
}

fn keys(b: &mut Build, m: &Model<'_>, system_key: &dyn Fn(u16) -> String) {
    let s = &m.settings;
    let p = |tr, en| pick(s.lang, tr, en);
    b.card(192.0, 60.0, 524.0, 140.0);
    row(
        b,
        74.0,
        p("Aç/kapa kısayolu", "Toggle hotkey"),
        p(
            "Basınca başlar, tekrar basınca durur",
            "Press to start, press again to stop",
        ),
    );
    b.button(
        Id::CaptureHotkey,
        Rect::new(530.0, 78.0, 170.0, 32.0),
        key_name(s.hotkey, s.lang, system_key),
        false,
    );
    row(
        b,
        136.0,
        p("Basılı tutma tuşu", "Hold key"),
        p("Basılı tutulduğu sürece tıklar", "Clicks while held down"),
    );
    b.button(
        Id::CaptureHold,
        Rect::new(530.0, 140.0, 170.0, 32.0),
        key_name(s.hold_key, s.lang, system_key),
        false,
    );
    b.muted(
        Rect::new(192.0, 214.0, 524.0, 40.0),
        p(
            "Yönetici olarak çalışan oyunlar için programı da yönetici olarak açın.",
            "For games running as administrator, run this app as administrator too.",
        ),
    );
}

fn updates(b: &mut Build, m: &Model<'_>) {
    let s = &m.settings;
    let p = |tr, en| pick(s.lang, tr, en);
    b.card(192.0, 60.0, 524.0, 130.0);
    row(
        b,
        74.0,
        p("Yeni sürümleri denetle", "Check for new versions"),
        p("Günde bir kez GitHub'a sorulur", "Asks GitHub once a day"),
    );
    b.toggle(Id::UpdateCheck, 654.0, 80.0, s.check_updates);
    let state = match m.check {
        Check::Busy => p("Denetleniyor…", "Checking…"),
        Check::Failed => p("Bağlanılamadı.", "Could not connect."),
        Check::Done if m.release.is_none() => p("Sürümünüz güncel.", "You are up to date."),
        _ => "",
    };
    b.text(
        Rect::new(210.0, 138.0, 320.0, 32.0),
        format!("v{}  {state}", env!("CARGO_PKG_VERSION")),
    );
    b.button(
        Id::CheckNow,
        Rect::new(540.0, 138.0, 160.0, 32.0),
        p("Şimdi denetle", "Check now"),
        false,
    );
    let Some(release) = m.release else {
        return;
    };
    b.card(192.0, 200.0, 524.0, 378.0);
    b.styled(
        Rect::new(210.0, 212.0, 488.0, 30.0),
        format!(
            "{} {} · {}",
            p("Yeni sürüm", "New version"),
            release.tag,
            p("neler değişti", "what changed")
        ),
        Size::Bold,
        Tone::Accent,
        Align::Left,
    );
    for (i, line) in release.notes.iter().enumerate() {
        let y = 250.0 + 22.0 * i as f32;
        b.styled(
            Rect::new(210.0, y, 488.0, 20.0),
            line.clone(),
            Size::Note,
            Tone::Muted,
            Align::Left,
        );
    }
    b.button(
        Id::Download,
        Rect::new(210.0, 530.0, 160.0, 32.0),
        p("İndir", "Download"),
        true,
    );
    b.button(
        Id::SkipUpdate,
        Rect::new(380.0, 530.0, 160.0, 32.0),
        p("Bu sürümü atla", "Skip this version"),
        false,
    );
}

fn open_menu(b: &mut Build, m: &Model<'_>, menu: Menu) {
    let Some(anchor) = b
        .widgets
        .iter()
        .find(|w| w.id == Some(Id::Open(menu)))
        .map(|w| w.rect)
    else {
        return;
    };
    let top = anchor.y + anchor.h + 4.0;
    b.card(anchor.x - 4.0, top - 4.0, anchor.w + 8.0, 68.0);
    let selected = menu_selected(menu, &m.settings);
    for (i, label) in menu_items(menu, m.settings.lang).into_iter().enumerate() {
        let i = i as u8;
        b.add(
            Some(Id::Choice(i)),
            Rect::new(anchor.x, top + 30.0 * f32::from(i), anchor.w, 28.0),
            Kind::MenuItem {
                text: label.into(),
                selected: i == selected,
            },
        );
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
