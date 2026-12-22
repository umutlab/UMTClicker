use super::*;
use ac_core::settings::Button;

const F6: Binding = Binding::Key(0x75);

fn app() -> App {
    App::new(Settings::default(), false)
}

#[test]
fn hotkey_toggles_running() {
    let mut app = app();
    assert_eq!(
        app.input(RawInput::Down(F6), None).action,
        Some(Action::Start)
    );
    assert_eq!(app.input(RawInput::Down(F6), None).action, None);
    app.input(RawInput::Up(F6), None);
    assert_eq!(
        app.input(RawInput::Down(F6), None).action,
        Some(Action::Stop)
    );
}

#[test]
fn without_hooks_nothing_starts() {
    let mut app = app();
    app.block();
    assert_eq!(app.event(Event::UiStart).action, None);
    assert!(!app.running());
}

#[test]
fn engine_failure_stops_and_reports() {
    let mut app = app();
    app.event(Event::UiStart);
    assert_eq!(app.engine_stopped(5).action, Some(Action::Stop));
    assert_eq!(app.notice(), Some(Notice::SendFailed(5)));
}

#[test]
fn captures_a_point_with_the_hotkey_only() {
    let mut app = app();
    app.start_capture(CaptureTarget::Point);
    app.input(RawInput::Down(Binding::Key(0x41)), Some((7, 8)));
    assert_eq!(app.capture(), Some(CaptureTarget::Point));
    assert!(app.input(RawInput::Down(F6), Some((7, 8))).changed);
    assert_eq!(app.settings().position, Position::Fixed { x: 7, y: 8 });
    assert_eq!(app.capture(), None);
    assert!(!app.running());
}

#[test]
fn rejects_a_conflicting_capture_and_escape_cancels() {
    let mut app = app();
    app.change(Settings {
        button: Button::Middle,
        ..app.settings()
    });
    let before = app.settings();
    app.start_capture(CaptureTarget::Hotkey);
    assert!(!app.input(RawInput::Down(Binding::Middle), None).changed);
    assert_eq!(
        app.notice(),
        Some(Notice::Rejected(SettingsError::KeyConflictsButton))
    );
    app.input(RawInput::Up(Binding::Middle), None);
    app.start_capture(CaptureTarget::HoldKey);
    app.input(RawInput::Down(Binding::Key(VK_ESCAPE)), None);
    assert_eq!(app.capture(), None);
    assert_eq!(app.settings(), before);
}

#[test]
fn mouse_hook_only_when_a_mouse_button_matters() {
    let mut app = app();
    assert!(!app.needs_mouse_hook());
    app.start_capture(CaptureTarget::HoldKey);
    assert!(app.needs_mouse_hook());
    app.input(RawInput::Down(Binding::X2), None);
    app.input(RawInput::Up(Binding::X2), None);
    assert!(!app.needs_mouse_hook());
    app.change(Settings {
        mode: Mode::Hold,
        ..app.settings()
    });
    assert!(app.needs_mouse_hook());
    assert_eq!(app.engine_config().hold_vk, 0x06);
}

#[test]
fn held_key_after_capture_does_not_start() {
    let mut app = app();
    app.start_capture(CaptureTarget::Point);
    app.input(RawInput::Down(F6), Some((1, 2)));
    // Klavye tekrari: tus hala basili.
    assert_eq!(app.input(RawInput::Down(F6), None).action, None);
    app.input(RawInput::Up(F6), None);
    assert_eq!(
        app.input(RawInput::Down(F6), None).action,
        Some(Action::Start)
    );
}

#[test]
fn release_during_capture_is_not_lost() {
    let mut app = app();
    app.input(RawInput::Down(F6), None);
    app.start_capture(CaptureTarget::Point);
    app.input(RawInput::Up(F6), None);
    app.input(RawInput::Down(Binding::Key(VK_ESCAPE)), None);
    assert_eq!(
        app.input(RawInput::Down(F6), None).action,
        Some(Action::Start)
    );
}

#[test]
fn choosing_the_other_binding_swaps_them() {
    let mut app = app();
    app.start_capture(CaptureTarget::Hotkey);
    assert!(app.input(RawInput::Down(Binding::X1), None).changed);
    assert_eq!(app.settings().hotkey, Binding::X1);
    assert_eq!(app.settings().hold_key, F6);
}

#[test]
fn an_invalid_speed_blocks_starting_but_not_stopping() {
    let mut app = app();
    app.set_speed_valid(false);
    assert_eq!(app.input(RawInput::Down(F6), None).action, None);
    app.input(RawInput::Up(F6), None);
    app.set_speed_valid(true);
    app.input(RawInput::Down(F6), None);
    app.input(RawInput::Up(F6), None);
    app.set_speed_valid(false);
    assert_eq!(
        app.input(RawInput::Down(F6), None).action,
        Some(Action::Stop)
    );
}

#[test]
fn typing_keys_are_recognised() {
    for vk in [0x20, 0x0D, 0x31, 0x62, 0x6E, 0xBC, 0xBE] {
        assert!(types_into_ui(Binding::Key(vk)), "{vk:#x}");
    }
    assert!(!types_into_ui(F6));
    assert!(!types_into_ui(Binding::X1));
}

#[test]
fn watches_only_the_keys_in_use() {
    let mut app = app();
    assert_eq!(app.watched(), [Some(F6), None, None]);
    app.change(Settings {
        mode: Mode::Hold,
        duty: 40,
        ..app.settings()
    });
    assert_eq!(app.watched(), [Some(F6), Some(Binding::X1), None]);
    assert_eq!(app.engine_config().duty, 40);
}

#[test]
fn point_can_be_picked_with_the_hold_key() {
    let mut app = app();
    app.change(Settings {
        mode: Mode::Hold,
        ..app.settings()
    });
    app.start_capture(CaptureTarget::Point);
    assert!(app.input(RawInput::Down(Binding::X1), Some((3, 4))).changed);
    assert_eq!(app.settings().position, Position::Fixed { x: 3, y: 4 });
}

#[test]
fn cannot_start_while_waiting_for_a_key() {
    let mut app = app();
    app.start_capture(CaptureTarget::Point);
    assert_eq!(app.event(Event::UiStart).action, None);
    assert!(!app.running());
    app.cancel_capture();
    assert_eq!(app.event(Event::UiStart).action, Some(Action::Start));
}

#[test]
fn losing_focus_drops_key_capture_but_keeps_point_capture() {
    let mut app = app();
    app.start_capture(CaptureTarget::Hotkey);
    assert!(app.focus_lost());
    assert_eq!(app.capture(), None);
    // Nokta, başka pencerenin üstünde seçilir.
    app.start_capture(CaptureTarget::Point);
    assert!(!app.focus_lost());
    assert_eq!(app.capture(), Some(CaptureTarget::Point));
}

#[test]
fn hex_letters_typed_in_the_colour_box_are_not_shortcuts() {
    let a = Binding::Key(0x41);
    assert!(goes_to_field(a, Some(Field::Hex)));
    assert!(goes_to_field(Binding::Key(0x08), Some(Field::Rate)));
    assert!(!goes_to_field(a, Some(Field::Rate)));
    assert!(!goes_to_field(a, None));
    assert!(!goes_to_field(F6, Some(Field::Hex)));
}

#[test]
fn a_modifier_is_captured_when_released_so_alt_tab_does_not_bind_alt() {
    let alt = Binding::Key(0xA4);
    let mut app = app();
    app.start_capture(CaptureTarget::Hotkey);
    // Alt+Tab: basış gelir, odak gider, sonra bırakılır.
    app.input(RawInput::Down(alt), None);
    app.focus_lost();
    app.input(RawInput::Up(alt), None);
    assert_eq!(app.settings().hotkey, F6);
    // Tek başına basılıp bırakılırsa atanır.
    app.start_capture(CaptureTarget::Hotkey);
    app.input(RawInput::Down(alt), None);
    assert_eq!(app.capture(), Some(CaptureTarget::Hotkey));
    assert!(app.input(RawInput::Up(alt), None).changed);
    assert_eq!(app.settings().hotkey, alt);
}

#[test]
fn alt_tab_during_capture_binds_nothing() {
    let (alt, tab) = (Binding::Key(0xA4), Binding::Key(0x09));
    let mut app = app();
    app.start_capture(CaptureTarget::Hotkey);
    app.input(RawInput::Down(alt), None);
    // Tab, odak değişmeden önce gelir.
    app.input(RawInput::Down(tab), None);
    assert_eq!(app.capture(), Some(CaptureTarget::Hotkey));
    app.input(RawInput::Up(tab), None);
    app.input(RawInput::Up(alt), None);
    assert_eq!(app.settings().hotkey, F6);
}

#[test]
fn a_modifier_held_before_capture_is_not_bound_on_release() {
    let shift = Binding::Key(0xA0);
    let mut app = app();
    app.input(RawInput::Down(shift), None);
    app.start_capture(CaptureTarget::Hotkey);
    assert!(!app.input(RawInput::Up(shift), None).changed);
    assert_eq!(app.capture(), Some(CaptureTarget::Hotkey));
    assert_eq!(app.settings().hotkey, F6);
}

#[test]
fn a_point_can_be_picked_after_alt_tab_to_the_target() {
    let (alt, tab) = (Binding::Key(0xA4), Binding::Key(0x09));
    for pick in [F6, Binding::Key(VK_ESCAPE)] {
        let mut app = app();
        app.start_capture(CaptureTarget::Point);
        app.input(RawInput::Down(alt), None);
        app.input(RawInput::Down(tab), None);
        app.input(RawInput::Up(tab), None);
        app.input(RawInput::Up(alt), None);
        app.focus_lost();
        assert_eq!(app.capture(), Some(CaptureTarget::Point));
        // Alt bırakıldı: sıradaki tuş artık bileşim sayılmaz.
        app.input(RawInput::Down(pick), Some((7, 8)));
        assert_eq!(app.capture(), None, "{pick:?}");
        let fixed = app.settings().position == Position::Fixed { x: 7, y: 8 };
        assert_eq!(fixed, pick == F6);
    }
}

#[test]
fn the_reason_for_a_disabled_start_stays_visible() {
    let mut app = app();
    app.block();
    app.change(Settings {
        duty: 40,
        ..app.settings()
    });
    assert_eq!(app.notice(), Some(Notice::HooksFailed));
}

#[test]
fn a_duty_above_the_limit_is_pulled_down_like_the_speed() {
    assert_eq!(parse_duty("55"), Some((55, false)));
    assert_eq!(parse_duty("90"), Some((90, false)));
    // "95" yazılırken geçerli kalan son değer olan 9'a dönülmez.
    assert_eq!(parse_duty("95"), Some((90, true)));
    for bad in ["", "0", "00"] {
        assert_eq!(parse_duty(bad), None, "{bad}");
    }
}
