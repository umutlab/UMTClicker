use std::path::{Path, PathBuf};

/// Kurucunun exe yanına bıraktığı işaret; yoksa sürüm portable sayılır.
pub const INSTALLED_MARKER: &str = "installed.marker";
const FILE: &str = "UMTClicker.ini";

fn probe_name() -> String {
    format!(".write-test-{}", std::process::id())
}

fn writable(dir: &Path) -> bool {
    // Birlikte açılan iki kopya birbirinin denemesini bozmasın: ad sürece özel.
    let probe = dir.join(probe_name());
    // Önceden bırakılmış bir bağın hedefi kesilmesin: sil, yeni oluştur.
    let _ = std::fs::remove_file(&probe);
    let ok = std::fs::File::create_new(&probe).is_ok();
    // Deneme dosyası kalsa da zararsız.
    let _ = std::fs::remove_file(probe);
    ok
}

/// Kurulumda yapılan seçimler; portable sürümde okunmaz.
pub fn seed_file(exe_dir: &Path) -> Option<PathBuf> {
    exe_dir
        .join(INSTALLED_MARKER)
        .exists()
        .then(|| exe_dir.join("defaults.ini"))
}

/// Portable sürüm ayarı exe'nin yanında tutar; kurulu ya da yazılamıyorsa AppData.
pub fn settings_file(exe_dir: &Path, app_data: &Path) -> PathBuf {
    if !exe_dir.join(INSTALLED_MARKER).exists() && writable(exe_dir) {
        exe_dir.join(FILE)
    } else {
        app_data.join("UMTClicker").join(FILE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_next_to_exe_installed_in_app_data() {
        let root = std::env::temp_dir().join(format!("ac-paths2-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let app_data = root.join("roaming");
        let _ = std::fs::remove_file(root.join(INSTALLED_MARKER));
        assert_eq!(settings_file(&root, &app_data), root.join(FILE));
        let roaming = app_data.join("UMTClicker").join(FILE);
        assert_eq!(settings_file(&root.join("missing"), &app_data), roaming);
        std::fs::write(root.join(INSTALLED_MARKER), b"").unwrap();
        assert_eq!(settings_file(&root, &app_data), roaming);
    }

    #[test]
    fn install_choices_are_read_only_by_an_installed_copy() {
        let root = std::env::temp_dir().join(format!("ac-seed-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let _ = std::fs::remove_file(root.join(INSTALLED_MARKER));
        assert_eq!(seed_file(&root), None);
        std::fs::write(root.join(INSTALLED_MARKER), b"").unwrap();
        assert_eq!(seed_file(&root), Some(root.join("defaults.ini")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn write_probe_does_not_truncate_a_planted_link() {
        let root = std::env::temp_dir().join(format!("ac-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let victim = root.join("victim");
        std::fs::write(&victim, "keep").unwrap();
        std::fs::hard_link(&victim, root.join(probe_name())).unwrap();
        assert!(writable(&root));
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
