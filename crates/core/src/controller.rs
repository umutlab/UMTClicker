use crate::settings::Mode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    HotkeyDown,
    HotkeyUp,
    HoldDown,
    HoldUp,
    UiStart,
    UiStop,
    Fault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
}

/// Aç/kapa ve basılı tut modlarının durum makinesi.
#[derive(Debug)]
pub struct Controller {
    mode: Mode,
    running: bool,
    hotkey_held: bool,
}

impl Controller {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            running: false,
            hotkey_held: false,
        }
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// Mod değişirse çalışan tıklama durur.
    pub fn set_mode(&mut self, mode: Mode) -> Option<Action> {
        if self.mode == mode {
            return None;
        }
        self.mode = mode;
        self.switch(false)
    }

    pub fn handle(&mut self, event: Event) -> Option<Action> {
        match (event, self.mode) {
            (Event::HotkeyDown, Mode::Toggle) => {
                if std::mem::replace(&mut self.hotkey_held, true) {
                    return None;
                }
                self.switch(!self.running)
            }
            (Event::HotkeyUp, _) => {
                self.hotkey_held = false;
                None
            }
            (Event::HoldDown, Mode::Hold) => self.switch(true),
            (Event::HoldUp, Mode::Hold) => self.switch(false),
            (Event::UiStart, Mode::Toggle) => self.switch(true),
            (Event::UiStop | Event::Fault, _) => self.switch(false),
            (Event::HotkeyDown | Event::UiStart, Mode::Hold) => None,
            (Event::HoldDown | Event::HoldUp, Mode::Toggle) => None,
        }
    }

    fn switch(&mut self, on: bool) -> Option<Action> {
        if self.running == on {
            return None;
        }
        self.running = on;
        Some(if on { Action::Start } else { Action::Stop })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Event::*;

    #[test]
    fn toggle_ignores_key_repeat() {
        let mut c = Controller::new(Mode::Toggle);
        assert_eq!(c.handle(HotkeyDown), Some(Action::Start));
        assert_eq!(c.handle(HotkeyDown), None);
        assert_eq!(c.handle(HotkeyUp), None);
        assert_eq!(c.handle(HotkeyDown), Some(Action::Stop));
    }

    #[test]
    fn hold_runs_only_while_held() {
        let mut c = Controller::new(Mode::Hold);
        assert_eq!(c.handle(HoldDown), Some(Action::Start));
        assert_eq!(c.handle(HoldDown), None);
        assert_eq!(c.handle(HoldUp), Some(Action::Stop));
        assert_eq!(c.handle(UiStart), None);
        assert_eq!(c.handle(HotkeyDown), None);
    }

    #[test]
    fn toggle_ignores_hold_key() {
        let mut c = Controller::new(Mode::Toggle);
        assert_eq!(c.handle(HoldDown), None);
        assert!(!c.running());
    }

    #[test]
    fn fault_and_ui_stop_always_stop() {
        for event in [Fault, UiStop] {
            let mut c = Controller::new(Mode::Toggle);
            c.handle(UiStart);
            assert_eq!(c.handle(event), Some(Action::Stop));
            assert_eq!(c.handle(event), None);
        }
    }

    #[test]
    fn changing_mode_stops() {
        let mut c = Controller::new(Mode::Toggle);
        c.handle(UiStart);
        assert_eq!(c.set_mode(Mode::Toggle), None);
        assert_eq!(c.set_mode(Mode::Hold), Some(Action::Stop));
        assert!(!c.running());
    }
}
