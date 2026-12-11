//! Aynı oturumda en fazla iki kopya; ikincisi kendi ayar ve istatistiğiyle çalışır.
use ac_core::settings::{Binding, Corner, Mode, Settings};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError,
};
use windows_sys::Win32::System::Threading::CreateMutexW;

/// İlk ad 0.2.0 ile aynıdır: eski sürüm açıkken yenisi ikinci kopya olur.
const NAMES: [&str; 2] = ["Local\\UMTClicker.instance", "Local\\UMTClicker.instance.2"];
const VK_F7: u16 = 0x76;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    First,
    Second,
}

impl Slot {
    pub fn other(self) -> Slot {
        match self {
            Slot::First => Slot::Second,
            Slot::Second => Slot::First,
        }
    }

    /// `UMTClicker.ini` yolundan bu kopyanın `suffix` ile biten dosyası.
    pub fn file(self, settings: &Path, suffix: &str) -> PathBuf {
        let name = match self {
            Slot::First => "UMTClicker",
            Slot::Second => "UMTClicker-2",
        };
        settings.with_file_name(format!("{name}{suffix}"))
    }
}

/// `None`: iki kopya da açık.
pub fn claim() -> Option<Slot> {
    claim_from(NAMES)
}

fn claim_from(names: [&str; 2]) -> Option<Slot> {
    names
        .into_iter()
        .zip([Slot::First, Slot::Second])
        .find_map(|(name, slot)| take(name).then_some(slot))
}

/// Tutulan tutamaç bilerek kapatılmaz; süreçle birlikte ölür.
fn take(name: &str) -> bool {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: sıfır sonlu ad.
    let (mutex, error) = unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        (mutex, GetLastError())
    };
    if mutex.is_null() {
        // Yönetici olarak açık kopya erişimi reddeder; yuva dolu demektir.
        return error != ERROR_ACCESS_DENIED;
    }
    if error != ERROR_ALREADY_EXISTS {
        return true;
    }
    // Başkasının yuvası elde tutulursa o kapandıktan sonra da dolu görünürdü.
    // SAFETY: az önce açılan tutamaç.
    unsafe { CloseHandle(mutex) };
    false
}

/// Ortak bir tuş iki kopyayı birlikte başlatır ya da durdurur. Her kipte
/// yalnızca bir tuş çalışır: aç/kapada kısayol, basılı tutta tutma tuşu.
pub fn shares_key(one: &Settings, other: &Settings) -> bool {
    let active = |s: &Settings| match s.mode {
        Mode::Toggle => s.hotkey,
        Mode::Hold => s.hold_key,
    };
    active(one) == active(other)
}

/// İkinci kopyanın ilk ayarı: ilkiyle aynı, ama onunla birlikte başlamayacak
/// tuşlar ve göstergesi üst üste binmeyecek köşe.
pub fn second_defaults(first: Settings) -> Settings {
    let free = |candidates: [Binding; 4]| {
        candidates
            .into_iter()
            .find(|key| *key != first.hotkey && *key != first.hold_key)
    };
    let f = |n: u16| Binding::Key(VK_F7 + n);
    Settings {
        // İlk kopya en fazla iki tuş tutar; dört adaydan biri her zaman boştur.
        hotkey: free([f(0), f(1), f(2), f(3)]).unwrap_or(first.hotkey),
        hold_key: free([Binding::X2, Binding::X1, f(4), f(3)]).unwrap_or(first.hold_key),
        corner: if first.corner == Corner::TopLeft {
            Corner::TopRight
        } else {
            Corner::TopLeft
        },
        ..first
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_core::settings::{Mode, load, save};

    #[test]
    fn only_two_copies_get_a_slot() {
        let id = std::process::id();
        let names = [
            format!("Local\\ac-test-{id}-a"),
            format!("Local\\ac-test-{id}-b"),
        ];
        let names = [names[0].as_str(), names[1].as_str()];
        assert_eq!(claim_from(names), Some(Slot::First));
        assert_eq!(claim_from(names), Some(Slot::Second));
        assert_eq!(claim_from(names), None);
    }

    #[test]
    fn second_copy_keeps_its_own_files() {
        let path = Path::new("dir").join("UMTClicker.ini");
        assert_eq!(Slot::First.file(&path, ".ini"), path);
        assert_eq!(
            Slot::Second.file(&path, ".ini"),
            Path::new("dir").join("UMTClicker-2.ini")
        );
        assert_eq!(
            Slot::Second.file(&path, "-stats.txt"),
            Path::new("dir").join("UMTClicker-2-stats.txt")
        );
    }

    #[test]
    fn second_copy_never_starts_on_the_first_copys_keys() {
        let f7 = Binding::Key(VK_F7);
        for (hotkey, hold_key) in [
            (Binding::Key(0x75), Binding::X1),
            (f7, Binding::X2),
            (Binding::X2, f7),
            (Binding::X1, Binding::X2),
        ] {
            let first = Settings {
                hotkey,
                hold_key,
                cps: 42.0,
                ..Settings::default()
            };
            let second = second_defaults(first);
            for key in [second.hotkey, second.hold_key] {
                assert!(key != hotkey && key != hold_key, "{key:?}");
            }
            assert_ne!(second.hotkey, second.hold_key);
            assert_ne!(second.corner, first.corner);
            assert_eq!(second.cps, 42.0);
        }
    }

    #[test]
    fn second_copy_saves_settings_that_load_back() {
        let dir = std::env::temp_dir().join(format!("ac-slot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("UMTClicker-2.ini");
        let second = second_defaults(Settings::default());
        save(&path, &second).unwrap();
        assert_eq!(load(&path), (second, false));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn warns_only_for_keys_that_actually_start_a_copy() {
        let toggle = |hotkey, hold_key| Settings {
            hotkey,
            hold_key,
            ..Settings::default()
        };
        let hold = |hotkey, hold_key| Settings {
            mode: Mode::Hold,
            ..toggle(hotkey, hold_key)
        };
        let f = |n| Binding::Key(VK_F7 + n);
        // Aç/kapa kipinde tutma tuşu çalışmaz; ortak olması sorun değildir.
        let one = toggle(Binding::X2, Binding::X1);
        let two = toggle(Binding::X1, f(4));
        assert!(!shares_key(&one, &two));
        assert!(!shares_key(&two, &one));
        assert!(shares_key(&one, &toggle(Binding::X2, f(4))));
        // Basılı tut kipinde yalnızca tutma tuşu sayılır.
        assert!(shares_key(&two, &hold(f(0), Binding::X1)));
        assert!(!shares_key(&two, &hold(Binding::X1, f(0))));
    }
}
