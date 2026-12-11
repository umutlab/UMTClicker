//! Yeni sürüm bildirimi: sürüm karşılaştırma ve son denetimin kaydı.
use std::path::Path;

pub const NOTE_LINES: usize = 12;
pub const NOTE_CHARS: usize = 78;

/// `v1.2.3` ya da `1.2.3`; başka hiçbir biçim kabul edilmez.
pub fn parse_version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut number = || {
        let part = parts.next()?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let version = [number()?, number()?, number()?];
    parts.next().is_none().then_some(version)
}

pub fn newer(latest: &str, current: &str) -> bool {
    matches!((parse_version(latest), parse_version(current)), (Some(l), Some(c)) if l > c)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    /// Ekrana yazılacak satırlar.
    pub notes: Vec<String>,
}

/// Dışarıdan gelen satır: denetim ve yön değiştiren karakterler atılır,
/// Markdown işaretleri sadeleştirilir.
fn clean(line: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    let text: String = line.chars().filter(|c| !hidden(*c)).collect();
    let text = text.replace("**", "").replace('`', "");
    let text = text.trim().trim_start_matches('#').trim_start();
    let text = match text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")) {
        Some(item) => format!("• {item}"),
        None => text.to_string(),
    };
    text.chars().take(NOTE_CHARS).collect()
}

impl Release {
    pub fn new(tag: &str, body: &str) -> Option<Self> {
        parse_version(tag)?;
        let notes = body
            .lines()
            .map(clean)
            .filter(|l| !l.is_empty())
            .take(NOTE_LINES)
            .collect();
        Some(Self {
            tag: tag.to_string(),
            notes,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateState {
    /// Son denetimin gün numarası; günde bir kez sorulur.
    pub checked_day: u32,
    /// Kullanıcının atladığı sürüm.
    pub skipped: String,
    pub release: Option<Release>,
}

impl UpdateState {
    /// Gösterilecek yeni sürüm.
    pub fn offer(&self, current: &str) -> Option<&Release> {
        self.release
            .as_ref()
            .filter(|r| r.tag != self.skipped && newer(&r.tag, current))
    }

    /// Bozuk satırlar yok sayılır; notlar yeniden temizlenir.
    pub fn parse(text: &str) -> Self {
        let mut state = Self::default();
        let (mut tag, mut notes) = ("", String::new());
        for line in text.lines() {
            match line.split_once('=') {
                Some(("day", v)) => state.checked_day = v.parse().unwrap_or(0),
                Some(("skipped", v)) if parse_version(v).is_some() => state.skipped = v.into(),
                Some(("tag", v)) => tag = v,
                Some(("note", v)) => {
                    notes.push_str(v);
                    notes.push('\n');
                }
                _ => {}
            }
        }
        state.release = Release::new(tag, &notes);
        state
    }

    pub fn serialize(&self) -> String {
        let mut text = format!("day={}\nskipped={}\n", self.checked_day, self.skipped);
        if let Some(release) = &self.release {
            text.push_str(&format!("tag={}\n", release.tag));
            for note in &release.notes {
                // Madde imi `clean` tarafından yeniden üretilmez; olduğu gibi kalır.
                text.push_str(&format!("note={note}\n"));
            }
        }
        text
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).map_or_else(|_| Self::default(), |t| Self::parse(&t))
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::settings::replace_file(path, &self.serialize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_three_part_versions_only() {
        assert_eq!(parse_version("v0.3.0"), Some([0, 3, 0]));
        assert_eq!(parse_version("10.2.31"), Some([10, 2, 31]));
        for bad in [
            "",
            "v1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "v1.2.3-beta",
            "1.+2.3",
            "1..3",
            "../1.2.3",
        ] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
    }

    #[test]
    fn newer_compares_numbers_not_text() {
        assert!(newer("v0.10.0", "0.9.0"));
        assert!(!newer("v0.2.0", "0.2.0"));
        assert!(!newer("v0.1.9", "0.2.0"));
        assert!(!newer("garbage", "0.2.0"));
    }

    #[test]
    fn release_notes_are_short_plain_text() {
        let body =
            "## Yenilikler\r\n\r\n- **Hız** ayarı\n* `F6` düzeltildi\nkötü\u{202e}yazı\u{7}\n";
        let release = Release::new("v0.3.0", body).unwrap();
        assert_eq!(release.tag, "v0.3.0");
        assert_eq!(
            release.notes,
            ["Yenilikler", "• Hız ayarı", "• F6 düzeltildi", "kötüyazı"]
        );
        let long = format!("{}\n", "a".repeat(500)).repeat(100);
        let release = Release::new("v0.3.0", &long).unwrap();
        assert_eq!(release.notes.len(), NOTE_LINES);
        assert!(
            release
                .notes
                .iter()
                .all(|l| l.chars().count() <= NOTE_CHARS)
        );
        assert_eq!(Release::new("latest", "x"), None);
    }

    #[test]
    fn offers_only_newer_versions_that_were_not_skipped() {
        let mut state = UpdateState {
            release: Release::new("v0.3.0", "x"),
            ..UpdateState::default()
        };
        assert!(state.offer("0.2.0").is_some());
        assert!(state.offer("0.3.0").is_none());
        state.skipped = "v0.3.0".into();
        assert!(state.offer("0.2.0").is_none());
    }

    #[test]
    fn state_round_trips_and_rejects_damage() {
        let state = UpdateState {
            checked_day: 20_000,
            skipped: "v0.3.0".into(),
            release: Release::new("v0.4.0", "- a\n- b"),
        };
        assert_eq!(UpdateState::parse(&state.serialize()), state);
        assert_eq!(
            UpdateState::parse("day=x\ntag=evil\nnote=y"),
            UpdateState::default()
        );
        let path = std::env::temp_dir()
            .join(format!("ac-upd-{}", std::process::id()))
            .join("u.txt");
        state.save(&path).unwrap();
        assert_eq!(UpdateState::load(&path), state);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
