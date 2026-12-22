use crate::cps::{MAX_CPS, MIN_CPS};
use std::io::Write;
use std::path::Path;

const VK_LBUTTON: u16 = 0x01;
const VK_RBUTTON: u16 = 0x02;
const VK_ESCAPE: u16 = 0x1B;
const VK_F6: u16 = 0x75;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Toggle,
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// `Key` Windows sanal tuş kodudur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Key(u16),
    Middle,
    X1,
    X2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Cursor,
    Fixed { x: i32, y: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Tr,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Second,
    Minute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub cps: f64,
    pub mode: Mode,
    pub button: Button,
    pub hotkey: Binding,
    pub hold_key: Binding,
    pub position: Position,
    pub lang: Lang,
    /// Tuşun bir tıklama aralığının yüzde kaçında basılı kalacağı.
    pub duty: u8,
    /// Hızın girildiği ve gösterildiği birim; `cps` her zaman saniyede.
    pub unit: Unit,
    pub theme: Theme,
    /// `0xRRGGBB`.
    pub accent: u32,
    pub snow: bool,
    pub snow_amount: u16,
    pub snow_pause: bool,
    pub pinned: bool,
    pub sound: bool,
    pub volume: u8,
    pub indicator: bool,
    pub corner: Corner,
    pub indicator_size: u8,
    /// Açılışta günde bir kez yeni sürüm sorulur.
    pub check_updates: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsError {
    Cps,
    KeyConflictsButton,
    ReservedKey,
    SameBinding,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cps: 10.0,
            mode: Mode::Toggle,
            button: Button::Left,
            hotkey: Binding::Key(VK_F6),
            hold_key: Binding::X1,
            position: Position::Cursor,
            lang: Lang::Tr,
            duty: 10,
            unit: Unit::Second,
            theme: Theme::Dark,
            accent: 0x22_C55E,
            snow: true,
            snow_amount: 100,
            snow_pause: true,
            pinned: false,
            sound: true,
            volume: 50,
            indicator: true,
            corner: Corner::TopRight,
            indicator_size: 32,
            check_updates: true,
        }
    }
}

pub fn validate(s: &Settings) -> Result<(), SettingsError> {
    if !(MIN_CPS..=MAX_CPS).contains(&s.cps) {
        return Err(SettingsError::Cps);
    }
    let reserved = |b| matches!(b, Binding::Key(VK_LBUTTON | VK_RBUTTON | VK_ESCAPE));
    if reserved(s.hotkey) || reserved(s.hold_key) {
        return Err(SettingsError::ReservedKey);
    }
    let middle_used = s.hotkey == Binding::Middle || s.hold_key == Binding::Middle;
    if s.button == Button::Middle && middle_used {
        return Err(SettingsError::KeyConflictsButton);
    }
    if s.hotkey == s.hold_key {
        return Err(SettingsError::SameBinding);
    }
    Ok(())
}

fn parse_binding(text: &str) -> Option<Binding> {
    match text {
        "middle" => Some(Binding::Middle),
        "x1" => Some(Binding::X1),
        "x2" => Some(Binding::X2),
        // 0 ve 255 tuş değildir; 4-6 yukarıdaki fare tuşlarının öteki adıdır.
        _ => ranged(text.strip_prefix("key:")?, 1, 254)
            .filter(|vk| !matches!(vk, 4..=6))
            .map(Binding::Key),
    }
}

fn format_binding(binding: Binding) -> String {
    match binding {
        Binding::Middle => "middle".into(),
        Binding::X1 => "x1".into(),
        Binding::X2 => "x2".into(),
        Binding::Key(vk) => format!("key:{vk}"),
    }
}

fn parse_position(text: &str) -> Option<Position> {
    if text == "cursor" {
        return Some(Position::Cursor);
    }
    let (x, y) = text.split_once(',')?;
    Some(Position::Fixed {
        x: x.parse().ok()?,
        y: y.parse().ok()?,
    })
}

const CORNERS: [(&str, Corner); 4] = [
    ("top_left", Corner::TopLeft),
    ("top_right", Corner::TopRight),
    ("bottom_left", Corner::BottomLeft),
    ("bottom_right", Corner::BottomRight),
];

fn ranged<T: std::str::FromStr + PartialOrd>(value: &str, min: T, max: T) -> Option<T> {
    value.parse().ok().filter(|v| *v >= min && *v <= max)
}

fn apply_line(s: &mut Settings, key: &str, value: &str) -> Option<()> {
    match key {
        "cps" => s.cps = value.parse().ok()?,
        "duty" => s.duty = ranged(value, 1, 90)?,
        "unit" => {
            s.unit = match value {
                "second" => Unit::Second,
                "minute" => Unit::Minute,
                _ => return None,
            }
        }
        "theme" => {
            s.theme = match value {
                "dark" => Theme::Dark,
                "light" => Theme::Light,
                _ => return None,
            }
        }
        "accent" => {
            s.accent = u32::from_str_radix(value, 16)
                .ok()
                .filter(|c| *c <= 0xFF_FFFF)?
        }
        "snow" => s.snow = value.parse().ok()?,
        "snow_amount" => s.snow_amount = ranged(value, 10, 200)?,
        "snow_pause" => s.snow_pause = value.parse().ok()?,
        "pinned" => s.pinned = value.parse().ok()?,
        "update_check" => s.check_updates = value.parse().ok()?,
        "sound" => s.sound = value.parse().ok()?,
        "volume" => s.volume = ranged(value, 0, 100)?,
        "indicator" => s.indicator = value.parse().ok()?,
        "corner" => s.corner = CORNERS.iter().find(|c| c.0 == value)?.1,
        "indicator_size" => s.indicator_size = ranged(value, 16, 96)?,
        "mode" => {
            s.mode = match value {
                "toggle" => Mode::Toggle,
                "hold" => Mode::Hold,
                _ => return None,
            }
        }
        "button" => {
            s.button = match value {
                "left" => Button::Left,
                "right" => Button::Right,
                "middle" => Button::Middle,
                _ => return None,
            }
        }
        "hotkey" => s.hotkey = parse_binding(value)?,
        "hold_key" => s.hold_key = parse_binding(value)?,
        "position" => s.position = parse_position(value)?,
        "lang" => {
            s.lang = match value {
                "tr" => Lang::Tr,
                "en" => Lang::En,
                _ => return None,
            }
        }
        _ => return None,
    }
    Some(())
}

/// `anahtar=değer` satırlarını okur; tanınmayan ya da geçersiz içerik `None`.
pub fn parse(text: &str) -> Option<Settings> {
    let mut settings = Settings::default();
    let text = text.trim_start_matches('\u{feff}'); // Not Defteri işareti
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (key, value) = line.split_once('=')?;
        apply_line(&mut settings, key, value)?;
    }
    validate(&settings).ok()?;
    Some(settings)
}

pub fn serialize(s: &Settings) -> String {
    let mode = match s.mode {
        Mode::Toggle => "toggle",
        Mode::Hold => "hold",
    };
    let button = match s.button {
        Button::Left => "left",
        Button::Right => "right",
        Button::Middle => "middle",
    };
    let position = match s.position {
        Position::Cursor => "cursor".to_string(),
        Position::Fixed { x, y } => format!("{x},{y}"),
    };
    let lang = match s.lang {
        Lang::Tr => "tr",
        Lang::En => "en",
    };
    let unit = match s.unit {
        Unit::Second => "second",
        Unit::Minute => "minute",
    };
    let theme = match s.theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
    };
    let corner = CORNERS
        .iter()
        .find(|c| c.1 == s.corner)
        .map_or("top_right", |c| c.0);
    let extra = format!(
        "duty={}\nunit={unit}\ntheme={theme}\naccent={:06x}\nsnow={}\nsnow_amount={}\n\
         snow_pause={}\npinned={}\nsound={}\nvolume={}\nindicator={}\ncorner={corner}\n\
         indicator_size={}\nupdate_check={}\n",
        s.duty,
        s.accent,
        s.snow,
        s.snow_amount,
        s.snow_pause,
        s.pinned,
        s.sound,
        s.volume,
        s.indicator,
        s.indicator_size,
        s.check_updates,
    );
    format!(
        "{extra}cps={}\nmode={mode}\nbutton={button}\nhotkey={}\nhold_key={}\nposition={position}\nlang={lang}\n",
        s.cps,
        format_binding(s.hotkey),
        format_binding(s.hold_key),
    )
}

/// Bozuk dosyadan okunabilen satırlar; gerisi varsayılanda kalır.
fn salvage(text: &str) -> Settings {
    let text = text.trim_start_matches('\u{feff}');
    let pairs = || text.lines().filter_map(|l| l.trim().split_once('='));
    let mut all = Settings::default();
    for (key, value) in pairs() {
        // Okunamayan satır atlanır.
        let _ = apply_line(&mut all, key, value);
    }
    if validate(&all).is_ok() {
        return all;
    }
    // Satırlar birbiriyle çakışıyor: geçerliliği bozan satır alınmaz.
    // İki tuş yer değiştirmişse tek tek değil birlikte geçerlidir.
    let keys = Settings {
        hotkey: all.hotkey,
        hold_key: all.hold_key,
        ..Settings::default()
    };
    let mut kept = match validate(&keys) {
        Ok(()) => keys,
        Err(_) => Settings::default(),
    };
    for (key, value) in pairs() {
        let mut next = kept;
        if apply_line(&mut next, key, value).is_some() && validate(&next).is_ok() {
            kept = next;
        }
    }
    kept
}

/// İkinci değer `true` ise dosyanın okunamayan kısmı varsayılana döndü.
pub fn load(path: &Path) -> (Settings, bool) {
    match std::fs::read(path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            parse(&text).map_or_else(|| (salvage(&text), true), |s| (s, false))
        }
        Err(e) => (
            Settings::default(),
            e.kind() != std::io::ErrorKind::NotFound,
        ),
    }
}

/// Dosya var ama okunamıyor (ör. yedekleme programı kilitledi): içindeki sağlam
/// ayarların üstüne varsayılanlar yazılmamalı.
pub fn locked(path: &Path) -> bool {
    std::fs::read(path).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound)
}

/// Kurulumda yapılan seçimler (`seed`), kayıtlı ayardan yeniyse ya da kayıt
/// yoksa onun üstüne uygulanır. Bozuk seçim dosyası yok sayılır.
pub fn load_or_seed(path: &Path, seed: &Path) -> (Settings, bool) {
    let (settings, recovered) = load(path);
    let modified = |file: &Path| std::fs::metadata(file).and_then(|m| m.modified());
    let newer = match (modified(seed), modified(path)) {
        (Ok(seed), Ok(saved)) => seed > saved,
        (Ok(_), Err(e)) => e.kind() == std::io::ErrorKind::NotFound,
        _ => false,
    };
    if !newer {
        return (settings, recovered);
    }
    let seeded = std::fs::read_to_string(seed).ok().and_then(|text| {
        let mut seeded = settings;
        let text = text.trim_start_matches('\u{feff}');
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (key, value) = line.split_once('=')?;
            // Kurulum yalnızca bunları sorar; başka ayar değiştiremez.
            if matches!(key, "sound" | "snow" | "indicator" | "update_check") {
                apply_line(&mut seeded, key, value)?;
            }
        }
        validate(&seeded).ok()?;
        Some(seeded)
    });
    (seeded.unwrap_or(settings), recovered)
}

/// Dosyayı geçici bir kopya üzerinden değiştirir. Geçici ad önceden varsa
/// (bırakılmış bir bağ olabilir) içine yazılmaz: silinip yeniden oluşturulur.
pub(crate) fn replace_file(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // İki kopya aynı anda yazabilir; geçici ad sürece özeldir.
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    // Yoksa hata verir; asıl denetim `create_new`dadır.
    let _ = std::fs::remove_file(&temp);
    let written = std::fs::File::create_new(&temp).and_then(|mut file| {
        file.write_all(contents.as_bytes())?;
        // Elektrik kesilirse yeni ad boş bir dosyayı göstermesin.
        file.sync_all()
    });
    let result = written.and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        // Yarım kalan kopya birikmesin; asıl hata döner.
        let _ = std::fs::remove_file(&temp);
    }
    result
}

pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    replace_file(path, &serialize(settings))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ac-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("settings.json")
    }

    #[test]
    fn default_is_valid() {
        assert_eq!(validate(&Settings::default()), Ok(()));
    }

    #[test]
    fn rejects_conflicting_bindings() {
        let base = Settings::default();
        let middle = Settings {
            button: Button::Middle,
            hold_key: Binding::Middle,
            ..base
        };
        assert_eq!(validate(&middle), Err(SettingsError::KeyConflictsButton));
        for vk in [VK_LBUTTON, VK_RBUTTON, VK_ESCAPE] {
            let s = Settings {
                hotkey: Binding::Key(vk),
                ..base
            };
            assert_eq!(validate(&s), Err(SettingsError::ReservedKey), "{vk}");
        }
        let same = Settings {
            hold_key: base.hotkey,
            ..base
        };
        assert_eq!(validate(&same), Err(SettingsError::SameBinding));
    }

    #[test]
    fn rejects_cps_out_of_range() {
        for cps in [301.0, 0.0, f64::NAN] {
            let s = Settings {
                cps,
                ..Settings::default()
            };
            assert_eq!(validate(&s), Err(SettingsError::Cps));
        }
    }

    #[test]
    fn saves_and_loads() {
        let path = temp_file("roundtrip");
        let s = Settings {
            cps: 18.9,
            position: Position::Fixed { x: -5, y: 40 },
            ..Settings::default()
        };
        save(&path, &s).unwrap();
        save(&path, &s).unwrap();
        assert_eq!(load(&path), (s, false));
    }

    #[test]
    fn first_run_starts_from_the_installers_choices() {
        let path = temp_file("seed");
        let seed = path.with_file_name("defaults.ini");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&seed);
        assert_eq!(load_or_seed(&path, &seed), (Settings::default(), false));
        std::fs::write(&seed, "sound=false\r\nsnow=false\r\nindicator=true\r\n").unwrap();
        let (s, recovered) = load_or_seed(&path, &seed);
        assert_eq!(
            (s.sound, s.snow, s.indicator, recovered),
            (false, false, true, false)
        );
        // Bozuk seçim dosyası uyarı üretmez.
        std::fs::write(&seed, "sound=maybe").unwrap();
        assert_eq!(load_or_seed(&path, &seed), (Settings::default(), false));
    }

    #[test]
    fn a_newer_install_choice_updates_only_what_it_names() {
        let path = temp_file("reinstall");
        let seed = path.with_file_name("defaults.ini");
        let saved = Settings {
            cps: 18.9,
            ..Settings::default()
        };
        save(&path, &saved).unwrap();
        std::fs::write(&seed, "sound=false").unwrap();
        let stamp = |file: &Path, secs| {
            let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            let file = std::fs::File::options().write(true).open(file).unwrap();
            file.set_modified(time).unwrap();
        };
        // Kurulum kayıtlı ayardan yeni: seçim uygulanır, gerisi korunur.
        stamp(&path, 1_000);
        stamp(&seed, 2_000);
        let (s, _) = load_or_seed(&path, &seed);
        assert_eq!((s.sound, s.cps), (false, 18.9));
        // Ayar kurulumdan sonra kaydedildiyse programdaki seçim geçerli.
        stamp(&path, 3_000);
        assert!(load_or_seed(&path, &seed).0.sound);
    }

    #[test]
    fn an_install_choice_cannot_change_other_settings() {
        let path = temp_file("limits");
        let seed = path.with_file_name("defaults.ini");
        let _ = std::fs::remove_file(&path);
        std::fs::write(&seed, "\u{feff}sound=false\nhotkey=key:87\ncps=300\n").unwrap();
        let expected = Settings {
            sound: false,
            ..Settings::default()
        };
        assert_eq!(load_or_seed(&path, &seed), (expected, false));
    }

    #[test]
    fn update_check_is_on_by_default_and_can_be_turned_off() {
        assert!(Settings::default().check_updates);
        let off = parse("update_check=false").unwrap();
        assert!(!off.check_updates);
        assert_eq!(parse(&serialize(&off)), Some(off));
    }

    #[test]
    fn every_new_field_round_trips() {
        let s = Settings {
            duty: 55,
            unit: Unit::Minute,
            theme: Theme::Light,
            accent: 0x01_02AB,
            snow: false,
            snow_amount: 150,
            snow_pause: false,
            pinned: true,
            sound: false,
            volume: 80,
            indicator: false,
            corner: Corner::BottomLeft,
            indicator_size: 48,
            lang: Lang::En,
            ..Settings::default()
        };
        assert_eq!(parse(&serialize(&s)), Some(s));
    }

    #[test]
    fn a_file_from_the_first_version_keeps_its_values() {
        let old = "cps=25\nmode=hold\nbutton=left\nhotkey=key:117\nhold_key=x1\nposition=cursor\nlang=en\n";
        let s = parse(old).unwrap();
        assert_eq!((s.cps, s.lang, s.duty), (25.0, Lang::En, 10));
    }

    #[test]
    fn rejects_values_outside_their_range() {
        for line in [
            "duty=0",
            "duty=91",
            "volume=101",
            "indicator_size=4",
            "snow_amount=999",
        ] {
            assert_eq!(parse(line), None, "{line}");
        }
    }

    #[test]
    fn falls_back_to_default() {
        let path = temp_file("broken");
        let _ = std::fs::remove_file(&path);
        assert_eq!(load(&path), (Settings::default(), false));
        std::fs::write(&path, "{broken").unwrap();
        assert_eq!(load(&path), (Settings::default(), true));
        let bad = Settings {
            cps: 9999.0,
            ..Settings::default()
        };
        std::fs::write(&path, serialize(&bad)).unwrap();
        assert_eq!(load(&path), (Settings::default(), true));
    }

    #[test]
    fn one_bad_line_does_not_reset_the_other_settings() {
        let path = temp_file("salvage");
        let good = "cps=18.9\nlang=en\nhotkey=key:119\n";
        let expected = parse(good).unwrap();
        // Bozuk değer: yalnızca o satır varsayılana döner ve uyarılır.
        std::fs::write(&path, format!("{good}volume=yüksek\n")).unwrap();
        assert_eq!(load(&path), (expected, true));
        // Öncekilerle çakışan satır da yalnız kendisi düşer.
        std::fs::write(&path, format!("{good}hold_key=key:119\n")).unwrap();
        assert_eq!(load(&path), (expected, true));
        // Bozuk bir bayt bütün dosyayı okunamaz yapmaz.
        let mut bytes = good.as_bytes().to_vec();
        bytes.extend_from_slice(b"theme=\xFF\n");
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(load(&path), (expected, true));
    }

    #[test]
    fn swapped_keys_survive_a_bad_line() {
        let path = temp_file("order");
        std::fs::write(&path, "hotkey=x1\nhold_key=key:117\nvolume=?\n").unwrap();
        let (s, recovered) = load(&path);
        assert_eq!((s.hotkey, s.hold_key), (Binding::X1, Binding::Key(VK_F6)));
        assert!(recovered);
        // Aralık dışı hız da yer değiştirmiş tuşları götürmez.
        std::fs::write(&path, "hotkey=x1\nhold_key=key:117\ncps=500\n").unwrap();
        let s = load(&path).0;
        assert_eq!((s.hotkey, s.hold_key), (Binding::X1, Binding::Key(VK_F6)));
        assert_eq!(s.cps, 10.0);
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_file_is_told_apart_from_a_missing_one() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = temp_file("locked");
        let _ = std::fs::remove_file(&path);
        assert!(!locked(&path));
        save(&path, &Settings::default()).unwrap();
        assert!(!locked(&path));
        let held = std::fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(locked(&path));
        drop(held);
        assert!(!locked(&path));
    }

    #[test]
    fn rejects_key_codes_that_cannot_work() {
        // 0 basılı tutma denetimini kapatırdı; 4-6 fare tuşlarının öteki adıdır.
        for vk in [0, 4, 5, 6, 255, 40_000] {
            assert_eq!(parse(&format!("hold_key=key:{vk}")), None, "{vk}");
        }
    }

    #[test]
    fn a_failed_save_leaves_no_temporary_file() {
        let target = temp_file("leftover").with_file_name("target.ini");
        // Hedef bir klasör olduğundan yeniden adlandırma başarısız olur.
        std::fs::create_dir_all(&target).unwrap();
        assert!(save(&target, &Settings::default()).is_err());
        let left = std::fs::read_dir(target.parent().unwrap()).unwrap();
        assert!(
            left.flatten()
                .all(|f| f.path().extension() != Some("tmp".as_ref()))
        );
    }

    #[test]
    fn a_byte_order_mark_does_not_reset_the_settings() {
        let text = format!("\u{feff}{}", serialize(&Settings::default()));
        assert_eq!(parse(&text), Some(Settings::default()));
    }

    #[test]
    fn save_does_not_write_through_a_planted_link() {
        let dir = std::env::temp_dir().join(format!("ac-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let victim = dir.join("victim");
        std::fs::write(&victim, "keep").unwrap();
        let planted = dir.join(format!("a.{}.tmp", std::process::id()));
        std::fs::hard_link(&victim, planted).unwrap();
        save(&dir.join("a.ini"), &Settings::default()).unwrap();
        crate::stats::Stats::default()
            .save(&dir.join("a.txt"))
            .unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
