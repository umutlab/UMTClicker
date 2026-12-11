//! Ekrandaki öğeler: vuruş testi, odak sırası, sürgü. Windows'tan bağımsız.
use ac_core::settings::{Button, Corner, Lang, Theme};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    #[cfg(test)]
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    General,
    Appearance,
    Indicator,
    Sounds,
    Keys,
    Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Rate,
    Duty,
    Hex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Unit,
    Mode,
    Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slider {
    SnowAmount,
    IndicatorSize,
    Volume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id {
    TabSettings,
    TabClicker,
    Pin,
    Minimize,
    Close,
    Input(Field),
    Open(Menu),
    /// Açık listedeki sıra numarası.
    Choice(u8),
    CaptureHotkey,
    CaptureHold,
    Mouse(Button),
    Run,
    Nav(Page),
    Language(Lang),
    Range(u32),
    SetTheme(Theme),
    Accent(u32),
    Snow,
    SnowPause,
    Indicator,
    SetCorner(Corner),
    Sound,
    TestStart,
    TestStop,
    /// Ana pencerede yeni sürüm bildirimi.
    ShowUpdate,
    UpdateCheck,
    CheckNow,
    Download,
    SkipUpdate,
    Drag(Slider),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Small,
    Body,
    Bold,
    Title,
    Big,
    /// Sürüm notu satırı: sarılmaz, sığmayan kısmı kesilir.
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Muted,
    Accent,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Gear,
    Mouse,
    Pin,
    Minimize,
    Close,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Card,
    Line,
    Text {
        text: String,
        size: Size,
        tone: Tone,
        align: Align,
    },
    Segment {
        text: String,
        selected: bool,
    },
    Button {
        text: String,
        primary: bool,
    },
    Input {
        text: String,
        editing: bool,
    },
    Dropdown(String),
    MenuItem {
        text: String,
        selected: bool,
    },
    Toggle(bool),
    /// 0-1 arası konum.
    Slider(f32),
    Icon {
        icon: Icon,
        active: bool,
    },
    Nav {
        text: String,
        selected: bool,
    },
    /// 0-1 arası çubuk yükseklikleri.
    Bars(Vec<f32>),
    Swatch {
        color: u32,
        selected: bool,
    },
    Dot(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    /// `None` ise tıklanamaz.
    pub id: Option<Id>,
    pub rect: Rect,
    pub kind: Kind,
}

/// En üstteki (en son çizilen) tıklanabilir öğe.
pub fn hit(widgets: &[Widget], x: f32, y: f32) -> Option<&Widget> {
    widgets
        .iter()
        .rev()
        .find(|w| w.id.is_some() && w.rect.contains(x, y))
}

/// Sekme sırası çizim sırasıdır. Liste açıkken yalnızca liste öğeleri gezilir.
pub fn focus_next(widgets: &[Widget], current: Option<Id>, back: bool) -> Option<Id> {
    let menu = widgets
        .iter()
        .any(|w| matches!(w.kind, Kind::MenuItem { .. }));
    let order: Vec<Id> = widgets
        .iter()
        .filter(|w| !menu || matches!(w.kind, Kind::MenuItem { .. }))
        .filter_map(|w| w.id)
        .collect();
    let len = order.len();
    if len == 0 {
        return None;
    }
    let next = match current.and_then(|c| order.iter().position(|id| *id == c)) {
        Some(i) if back => (i + len - 1) % len,
        Some(i) => (i + 1) % len,
        None if back => len - 1,
        None => 0,
    };
    Some(order[next])
}

/// Öğe etkinleşince süren kutu düzenlemesi biter mi? Geçersiz hız varken
/// "Başlat" onu geri almamalı: yoksa eski hızla başlardı.
pub fn ends_edit(id: Id, speed_valid: bool) -> bool {
    match id {
        Id::Input(_) => false,
        Id::Run => speed_valid,
        _ => true,
    }
}

/// Boşluk/Enter bırakılınca bir kez etkiler; basılı tutmak yinelemez.
#[derive(Debug, Default)]
pub struct KeyArm(Option<u16>);

impl KeyArm {
    pub fn down(&mut self, key: u16, repeat: bool) {
        if !repeat {
            self.0 = Some(key);
        }
    }

    pub fn up(&mut self, key: u16) -> bool {
        self.0.take_if(|armed| *armed == key).is_some()
    }
}

/// Sürgü üzerindeki fare konumu → 0-1.
pub fn slider_at(rect: Rect, x: f32) -> f32 {
    ((x - rect.x) / rect.w).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: Option<Id>, x: f32) -> Widget {
        Widget {
            id,
            rect: Rect::new(x, 0.0, 10.0, 10.0),
            kind: Kind::Card,
        }
    }

    #[test]
    fn hit_picks_the_topmost_clickable() {
        let widgets = [
            item(Some(Id::Pin), 0.0),
            item(Some(Id::Close), 5.0),
            item(None, 5.0),
        ];
        assert_eq!(hit(&widgets, 7.0, 5.0).and_then(|w| w.id), Some(Id::Close));
        assert_eq!(hit(&widgets, 2.0, 5.0).and_then(|w| w.id), Some(Id::Pin));
        assert!(hit(&widgets, 40.0, 5.0).is_none());
    }

    #[test]
    fn tab_order_wraps_both_ways() {
        let widgets = [item(Some(Id::Pin), 0.0), item(Some(Id::Close), 20.0)];
        assert_eq!(focus_next(&widgets, None, false), Some(Id::Pin));
        assert_eq!(focus_next(&widgets, Some(Id::Close), false), Some(Id::Pin));
        assert_eq!(focus_next(&widgets, Some(Id::Pin), true), Some(Id::Close));
    }

    #[test]
    fn slider_position_is_clamped() {
        let r = Rect::new(10.0, 0.0, 100.0, 10.0);
        assert_eq!(slider_at(r, 0.0), 0.0);
        assert_eq!(slider_at(r, 60.0), 0.5);
        assert_eq!(slider_at(r, 500.0), 1.0);
    }

    #[test]
    fn run_does_not_discard_an_invalid_speed() {
        assert!(!ends_edit(Id::Run, false));
        assert!(ends_edit(Id::Run, true));
        assert!(ends_edit(Id::Pin, false));
        assert!(!ends_edit(Id::Input(Field::Rate), true));
    }

    #[test]
    fn a_key_acts_once_when_released() {
        let mut arm = KeyArm::default();
        assert!(!arm.up(32), "baska yerde basilan tus");
        arm.down(32, false);
        arm.down(32, true);
        assert!(arm.up(32));
        assert!(!arm.up(32));
        arm.down(13, true);
        assert!(!arm.up(13), "yalnizca tekrar gorulduyse");
    }
}
