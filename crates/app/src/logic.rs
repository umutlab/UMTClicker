//! Pencereden bağımsız uygulama durumu.
use crate::hooks::RawInput;
use crate::widgets::Field;
use ac_core::controller::{Action, Controller, Event};
use ac_core::settings::{Binding, Mode, Position, Settings, SettingsError, validate};
use ac_engine::Config;

const VK_ESCAPE: u16 = 0x1B;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureTarget {
    Hotkey,
    HoldKey,
    Point,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Recovered,
    HooksFailed,
    Rejected(SettingsError),
    SendFailed(u32),
}

/// Çağıranın yapması gerekenler.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub action: Option<Action>,
    pub changed: bool,
}

pub struct App {
    settings: Settings,
    controller: Controller,
    capture: Option<CaptureTarget>,
    /// Yakalama sırasında basılan son ayar tuşu.
    pressed_modifier: Option<Binding>,
    chorded: bool,
    notice: Option<Notice>,
    /// Kanca yoksa durdurma kısayolu da yoktur; başlatma reddedilir.
    blocked: bool,
    /// Hız kutusu boş ya da geçersizken başlatılamaz.
    speed_valid: bool,
    /// Yakalamada tüketilen tuş; bırakılana kadar tekrarları yok sayılır.
    swallow: Option<Binding>,
}

/// Binding'in sanal tuş kodu.
pub fn vk_of(binding: Binding) -> u16 {
    match binding {
        Binding::Key(vk) => vk,
        Binding::Middle => 0x04,
        Binding::X1 => 0x05,
        Binding::X2 => 0x06,
    }
}

/// Odak bizim penceremizdeyken yazıya ya da düğmeye giden tuşlar.
pub fn types_into_ui(binding: Binding) -> bool {
    // Boşluk, Enter, rakamlar, sayı tuş takımı, virgül ve nokta.
    matches!(
        binding,
        Binding::Key(0x20 | 0x0D | 0x30..=0x39 | 0x60..=0x69 | 0x6E | 0xBC | 0xBE)
    )
}

/// Shift, Ctrl, Alt ve Windows tuşları: başka tuşlarla birlikte kullanılır.
fn is_modifier(binding: Binding) -> bool {
    matches!(
        binding,
        Binding::Key(0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
    )
}

/// Düzenlenen kutuya giden ek tuşlar: geri silme ve renk kutusunda A-F.
pub fn goes_to_field(binding: Binding, editing: Option<Field>) -> bool {
    matches!(
        (binding, editing),
        (Binding::Key(0x08), Some(_)) | (Binding::Key(0x41..=0x46), Some(Field::Hex))
    )
}

/// Görev döngüsü kutusu: (değer, sınıra çekildi mi). Sıfır ve boş geçersizdir.
pub fn parse_duty(text: &str) -> Option<(u8, bool)> {
    let typed: u8 = text.parse().ok().filter(|v| *v > 0)?;
    Some((typed.min(90), typed > 90))
}

impl App {
    pub fn new(settings: Settings, recovered: bool) -> Self {
        Self {
            settings,
            controller: Controller::new(settings.mode),
            capture: None,
            pressed_modifier: None,
            chorded: false,
            notice: recovered.then_some(Notice::Recovered),
            blocked: false,
            speed_valid: true,
            swallow: None,
        }
    }

    pub fn set_speed_valid(&mut self, valid: bool) {
        self.speed_valid = valid;
    }

    pub fn speed_valid(&self) -> bool {
        self.speed_valid
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    pub fn capture(&self) -> Option<CaptureTarget> {
        self.capture
    }

    pub fn notice(&self) -> Option<Notice> {
        // Başlatmanın neden kapalı olduğu her zaman görünür kalır.
        self.notice.or(self.blocked.then_some(Notice::HooksFailed))
    }

    pub fn running(&self) -> bool {
        self.controller.running()
    }

    pub fn block(&mut self) {
        self.blocked = true;
        self.notice = Some(Notice::HooksFailed);
    }

    /// Fare kancası her fare hareketinde çalışır; yalnızca gerektiğinde kurulur.
    pub fn needs_mouse_hook(&self) -> bool {
        let is_mouse = |b| !matches!(b, Binding::Key(_));
        self.capture.is_some()
            || self.swallow.is_some_and(is_mouse)
            || is_mouse(self.settings.hotkey)
            || (self.settings.mode == Mode::Hold && is_mouse(self.settings.hold_key))
    }

    /// Kancaların iletmesi gereken tuşlar.
    pub fn watched(&self) -> [Option<Binding>; 3] {
        let s = self.settings;
        [
            Some(s.hotkey),
            (s.mode == Mode::Hold).then_some(s.hold_key),
            self.swallow,
        ]
    }

    pub fn engine_config(&self) -> Config {
        let s = self.settings;
        Config {
            cps: s.cps,
            button: s.button,
            fixed: match s.position {
                Position::Fixed { x, y } => Some((x, y)),
                Position::Cursor => None,
            },
            hold_vk: if s.mode == Mode::Hold {
                vk_of(s.hold_key)
            } else {
                0
            },
            duty: s.duty,
            dry_run: false,
        }
    }

    pub fn event(&mut self, event: Event) -> Outcome {
        let starts = matches!(event, Event::HotkeyDown | Event::HoldDown | Event::UiStart);
        // Yakalama sürerken başlanırsa sıradaki kısayol durdurmak yerine yakalanır.
        let cannot_start = !self.speed_valid || self.capture.is_some();
        if self.blocked || (starts && cannot_start && !self.running()) {
            return Outcome::default();
        }
        let action = self.controller.handle(event);
        if action == Some(Action::Start) {
            self.notice = None;
        }
        Outcome {
            action,
            changed: false,
        }
    }

    /// Motor kendiliğinden durdu: tuş bırakıldı ya da girdi gönderilemedi.
    pub fn engine_stopped(&mut self, error: u32) -> Outcome {
        let event = if error == 0 && self.settings.mode == Mode::Hold {
            Event::HoldUp
        } else {
            Event::Fault
        };
        if error != 0 {
            self.notice = Some(Notice::SendFailed(error));
        }
        self.event(event)
    }

    /// Doğrulanan ayarı uygular; mod değişirse çalışma durur.
    pub fn change(&mut self, settings: Settings) -> Outcome {
        if let Err(error) = validate(&settings) {
            self.notice = Some(Notice::Rejected(error));
            return Outcome::default();
        }
        self.settings = settings;
        self.notice = None;
        Outcome {
            action: self.controller.set_mode(settings.mode),
            changed: true,
        }
    }

    pub fn start_capture(&mut self, target: CaptureTarget) -> Outcome {
        let outcome = self.event(Event::UiStop);
        self.capture = Some(target);
        self.pressed_modifier = None;
        self.chorded = false;
        self.notice = None;
        outcome
    }

    pub fn cancel_capture(&mut self) {
        self.capture = None;
    }

    /// Odak başka pencereye geçti: oyunda basılan tuş kısayol olmasın. Nokta
    /// seçimi başka pencerenin üstünde yapıldığı için sürer.
    pub fn focus_lost(&mut self) -> bool {
        let drop = matches!(
            self.capture,
            Some(CaptureTarget::Hotkey | CaptureTarget::HoldKey)
        );
        if drop {
            self.capture = None;
        }
        drop
    }

    /// Ayar tuşları bırakılınca alınır; böylece Alt+Tab gibi bileşimler atanmaz.
    /// `None`: girdi yakalamayı ilgilendirmiyor, normal işlenir.
    fn capture_input(
        &mut self,
        target: CaptureTarget,
        binding: Binding,
        down: bool,
        cursor: Option<(i32, i32)>,
    ) -> Option<Outcome> {
        if is_modifier(binding) {
            if down {
                self.pressed_modifier = Some(binding);
                return Some(Outcome::default());
            }
            let own_press = self.pressed_modifier == Some(binding) && !self.chorded;
            if self.pressed_modifier == Some(binding) {
                // Bileşim bitti; sonraki tuş (ör. Alt+Tab'dan sonra F6) tek başınadır.
                self.pressed_modifier = None;
                self.chorded = false;
            }
            return own_press.then(|| self.finish_capture(target, binding, cursor));
        }
        if !down {
            return None;
        }
        self.swallow = Some(binding);
        // Alt ya da Windows basılıyken gelen tuş sistem bileşimidir.
        if matches!(
            self.pressed_modifier,
            Some(Binding::Key(0x12 | 0x5B | 0x5C | 0xA4 | 0xA5))
        ) {
            self.chorded = true;
            return Some(Outcome::default());
        }
        Some(self.finish_capture(target, binding, cursor))
    }

    /// Yakalama sürüyorsa girdiyi ona verir, değilse kısayol olarak işler.
    pub fn input(&mut self, input: RawInput, cursor: Option<(i32, i32)>) -> Outcome {
        let (binding, down) = match input {
            RawInput::Down(b) => (b, true),
            RawInput::Up(b) => (b, false),
        };
        if self.swallow == Some(binding) {
            if down {
                return Outcome::default();
            }
            self.swallow = None;
        }
        // Bırakma olayları yakalama sırasında da denetleyiciye ulaşmalı.
        if let Some(target) = self.capture
            && let Some(outcome) = self.capture_input(target, binding, down, cursor)
        {
            return outcome;
        }
        if binding == self.settings.hotkey {
            self.event(if down {
                Event::HotkeyDown
            } else {
                Event::HotkeyUp
            })
        } else if binding == self.settings.hold_key {
            self.event(if down { Event::HoldDown } else { Event::HoldUp })
        } else {
            Outcome::default()
        }
    }

    fn finish_capture(
        &mut self,
        target: CaptureTarget,
        binding: Binding,
        cursor: Option<(i32, i32)>,
    ) -> Outcome {
        let old = self.settings;
        if binding == Binding::Key(VK_ESCAPE) {
            self.capture = None;
            return Outcome::default();
        }
        let new = match target {
            // Öteki tuş seçilirse ikisi yer değiştirir.
            CaptureTarget::Hotkey => Settings {
                hotkey: binding,
                hold_key: if binding == old.hold_key {
                    old.hotkey
                } else {
                    old.hold_key
                },
                ..old
            },
            CaptureTarget::HoldKey => Settings {
                hold_key: binding,
                hotkey: if binding == old.hotkey {
                    old.hold_key
                } else {
                    old.hotkey
                },
                ..old
            },
            // Konum seçerken kısayol (basılı tut kipinde tutma tuşu da) ve Esc geçerli.
            CaptureTarget::Point => match cursor {
                Some((x, y))
                    if binding == old.hotkey
                        || (old.mode == Mode::Hold && binding == old.hold_key) =>
                {
                    Settings {
                        position: Position::Fixed { x, y },
                        ..old
                    }
                }
                _ => return Outcome::default(),
            },
        };
        self.capture = None;
        self.change(new)
    }
}

#[cfg(test)]
#[path = "logic_tests.rs"]
mod tests;
