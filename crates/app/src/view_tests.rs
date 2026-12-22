use super::*;

fn scenes(check: impl Fn(&Scene, &str)) {
    let mut stats = Stats::default();
    stats.record(100, 5, 1000);
    let release = Release::new("v9.9.9", &"- satır\n".repeat(20));
    for lang in [Lang::Tr, Lang::En] {
        for mode in [Mode::Toggle, Mode::Hold] {
            for (tab, page) in [
                (Tab::Clicker, Page::General),
                (Tab::Settings, Page::General),
                (Tab::Settings, Page::Appearance),
                (Tab::Settings, Page::Indicator),
                (Tab::Settings, Page::Sounds),
                (Tab::Settings, Page::Keys),
                (Tab::Settings, Page::Update),
            ] {
                let view = View {
                    tab,
                    page,
                    ..View::default()
                };
                let model = Model {
                    settings: Settings {
                        lang,
                        mode,
                        ..Settings::default()
                    },
                    view: &view,
                    running: false,
                    sent: 0,
                    measured: 0.0,
                    capture: None,
                    notice: None,
                    save_failed: false,
                    stats: &stats,
                    today: 100,
                    release: release.as_ref(),
                    check: Check::Idle,
                };
                let scene = scene(&model, &|vk| format!("VK {vk}"));
                check(&scene, &format!("{lang:?} {mode:?} {tab:?} {page:?}"));
            }
        }
    }
}

#[test]
fn clickable_widgets_fit_the_window_and_never_overlap() {
    scenes(|scene, name| {
        let clickable: Vec<&Widget> = scene.widgets.iter().filter(|w| w.id.is_some()).collect();
        for (i, a) in clickable.iter().enumerate() {
            let r = a.rect;
            assert!(
                r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= scene.size.0 && r.y + r.h <= scene.size.1,
                "{name}: {:?}",
                a.id
            );
            for other in &clickable[i + 1..] {
                assert!(
                    !r.overlaps(&other.rect),
                    "{name}: {:?} {:?}",
                    a.id,
                    other.id
                );
                assert_ne!(a.id, other.id, "{name}");
            }
        }
    });
}

#[test]
fn open_menu_stays_inside_the_window() {
    for menu in [Menu::Unit, Menu::Mode, Menu::Position] {
        let view = View {
            menu: Some(menu),
            ..View::default()
        };
        let stats = Stats::default();
        let model = Model {
            settings: Settings::default(),
            view: &view,
            running: false,
            sent: 0,
            measured: 0.0,
            capture: None,
            notice: None,
            save_failed: false,
            stats: &stats,
            today: 0,
            release: None,
            check: Check::Idle,
        };
        let scene = scene(&model, &|_| String::new());
        let items: Vec<&Widget> = scene
            .widgets
            .iter()
            .filter(|w| matches!(w.id, Some(Id::Choice(_))))
            .collect();
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|w| w.rect.y + w.rect.h <= scene.size.1));
    }
}

#[test]
fn rate_follows_the_chosen_unit() {
    let mut s = Settings {
        cps: 18.9,
        ..Settings::default()
    };
    assert_eq!(rate_text(&s), "18,9");
    s.unit = Unit::Minute;
    s.lang = Lang::En;
    assert_eq!(rate_text(&s), "1134");
}

#[test]
fn the_main_window_announces_only_an_offered_release() {
    let view = View::default();
    let stats = Stats::default();
    let release = Release::new("v0.3.0", "- a");
    let shown = |release: Option<&Release>, check_updates| {
        let model = Model {
            settings: Settings {
                check_updates,
                ..Settings::default()
            },
            view: &view,
            running: false,
            sent: 0,
            measured: 0.0,
            capture: None,
            notice: None,
            save_failed: false,
            stats: &stats,
            today: 0,
            release,
            check: Check::Idle,
        };
        let scene = scene(&model, &|_| String::new());
        scene.widgets.iter().any(|w| w.id == Some(Id::ShowUpdate))
    };
    assert!(shown(release.as_ref(), true));
    assert!(!shown(release.as_ref(), false));
    assert!(!shown(None, true));
}

#[test]
fn the_shared_key_warning_follows_the_flag() {
    let stats = Stats::default();
    let warned = |shared_key| {
        let view = View {
            shared_key,
            ..View::default()
        };
        let model = Model {
            settings: Settings::default(),
            view: &view,
            running: false,
            sent: 0,
            measured: 0.0,
            capture: None,
            notice: None,
            save_failed: false,
            stats: &stats,
            today: 0,
            release: None,
            check: Check::Idle,
        };
        let scene = scene(&model, &|_| String::new());
        scene.widgets.iter().any(
            |w| matches!(&w.kind, Kind::Text { text, .. } if text.starts_with("Diğer UMTClicker")),
        )
    };
    assert!(warned(true));
    assert!(!warned(false));
}

#[test]
fn the_settings_page_fits_a_small_or_heavily_scaled_screen() {
    // (Windows ölçeği, çalışma alanı)
    for (dpi, work) in [(96, (1366, 728)), (120, (1366, 728)), (192, (1920, 1032))] {
        let used = fit_dpi(dpi, work) as f32 / 96.0;
        assert!(SETTINGS_SIZE.0 * used <= work.0 as f32, "{dpi}");
        assert!(SETTINGS_SIZE.1 * used <= work.1 as f32, "{dpi}");
    }
    // Sığıyorsa Windows'un ölçeği değişmez.
    assert_eq!(fit_dpi(144, (2560, 1392)), 144);
    assert_eq!(fit_dpi(96, (0, 0)), 96);
}
