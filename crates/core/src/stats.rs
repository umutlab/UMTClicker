//! Yerel kullanım istatistikleri: gün başına tek kayıt.
use std::path::Path;

/// Saklanan en fazla gün sayısı.
const KEEP: usize = 400;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Totals {
    pub clicks: u64,
    pub millis: u64,
    pub sessions: u64,
}

impl Totals {
    pub fn average_cps(&self) -> f64 {
        if self.millis == 0 {
            0.0
        } else {
            self.clicks as f64 * 1000.0 / self.millis as f64
        }
    }

    fn add(&mut self, other: Totals) {
        self.clicks = self.clicks.saturating_add(other.clicks);
        self.millis = self.millis.saturating_add(other.millis);
        self.sessions = self.sessions.saturating_add(other.sessions);
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Stats {
    /// 1970-01-01'den bu yana gün numarasına göre sıralı.
    days: Vec<(u32, Totals)>,
}

impl Stats {
    fn add_day(&mut self, day: u32, totals: Totals) {
        match self.days.binary_search_by_key(&day, |d| d.0) {
            Ok(i) => self.days[i].1.add(totals),
            Err(i) => self.days.insert(i, (day, totals)),
        }
        if self.days.len() > KEEP {
            self.days.drain(..self.days.len() - KEEP);
        }
    }

    /// Bir tıklama oturumunu o güne ekler; boş oturum sayılmaz.
    pub fn record(&mut self, day: u32, clicks: u64, millis: u64) {
        if clicks > 0 {
            self.add_day(
                day,
                Totals {
                    clicks,
                    millis,
                    sessions: 1,
                },
            );
        }
    }

    /// Son `days` günün toplamı (bugün dahil).
    pub fn totals(&self, today: u32, days: u32) -> Totals {
        let first = today.saturating_sub(days.saturating_sub(1));
        let mut sum = Totals::default();
        for (_, t) in self.days.iter().filter(|d| (first..=today).contains(&d.0)) {
            sum.add(*t);
        }
        sum
    }

    /// Eskiden yeniye, gün başına tıklama.
    pub fn series(&self, today: u32, days: u32) -> Vec<u64> {
        let first = today.saturating_sub(days.saturating_sub(1));
        let mut series = vec![0; (today - first + 1) as usize];
        for (day, t) in self.days.iter().filter(|d| (first..=today).contains(&d.0)) {
            series[(day - first) as usize] = t.clicks;
        }
        series
    }

    /// Bozuk satırlar atlanır; istatistik kaybı programı durdurmaz.
    pub fn parse(text: &str) -> Self {
        let mut stats = Self::default();
        for line in text.lines() {
            let fields: Option<Vec<u64>> =
                line.split_whitespace().map(|f| f.parse().ok()).collect();
            if let Some([day, clicks, millis, sessions]) = fields.as_deref()
                && let Ok(day) = u32::try_from(*day)
            {
                let totals = Totals {
                    clicks: *clicks,
                    millis: *millis,
                    sessions: *sessions,
                };
                stats.add_day(day, totals);
            }
        }
        stats
    }

    pub fn serialize(&self) -> String {
        self.days
            .iter()
            .map(|(d, t)| format!("{d} {} {} {}\n", t.clicks, t.millis, t.sessions))
            .collect()
    }

    /// Dosya yoksa boş; varsa ama okunamıyorsa hata (üstüne yazılmamalı).
    pub fn load(path: &Path) -> std::io::Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Self::parse(&String::from_utf8_lossy(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn merge(&mut self, other: &Stats) {
        for (day, totals) in &other.days {
            self.add_day(*day, *totals);
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::settings::replace_file(path, &self.serialize())
    }
}

/// 1970-01-01'den bu yana gün numarası (Howard Hinnant'ın algoritması).
pub fn day_number(year: i32, month: u32, day: u32) -> u32 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    u32::try_from(era * 146_097 + doe - 719_468).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_of_one_day_add_up() {
        let mut stats = Stats::default();
        stats.record(100, 50, 5_000);
        stats.record(100, 30, 1_000);
        stats.record(100, 0, 0);
        let t = stats.totals(100, 7);
        assert_eq!((t.clicks, t.millis, t.sessions), (80, 6_000, 2));
        assert!((t.average_cps() - 13.333).abs() < 0.01);
        assert_eq!(Totals::default().average_cps(), 0.0);
    }

    #[test]
    fn range_covers_only_the_last_days() {
        let mut stats = Stats::default();
        stats.record(90, 1, 1);
        stats.record(100, 2, 1);
        stats.record(98, 5, 1);
        assert_eq!(stats.totals(100, 7).clicks, 7);
        assert_eq!(stats.series(100, 4), [0, 5, 0, 2]);
    }

    #[test]
    fn survives_a_round_trip_and_skips_bad_lines() {
        let mut stats = Stats::default();
        stats.record(100, 2, 3);
        let text = format!("garbage\n{}1 2\n", stats.serialize());
        assert_eq!(Stats::parse(&text), stats);
    }

    #[test]
    fn keeps_a_bounded_history() {
        let mut stats = Stats::default();
        for day in 0..500 {
            stats.record(day, 1, 1);
        }
        assert_eq!(stats.totals(499, 1000).sessions, KEEP as u64);
    }

    #[test]
    fn numbers_days_from_the_epoch() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(day_number(2000, 3, 1), 11017);
        assert_eq!(day_number(2026, 12, 11), 20798);
    }

    #[test]
    fn one_damaged_byte_does_not_erase_the_history() {
        let path = std::env::temp_dir().join(format!("ac-stats-byte-{}", std::process::id()));
        std::fs::write(&path, b"100 5 1000 1\n\xFF\xFE\n101 7 1000 1\n").unwrap();
        assert_eq!(Stats::load(&path).unwrap().totals(101, 7).clicks, 12);
        std::fs::remove_file(&path).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn an_unreadable_file_is_not_an_empty_history() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = std::env::temp_dir().join(format!("ac-stats-lock-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert_eq!(Stats::load(&path).unwrap(), Stats::default());
        std::fs::write(&path, "100 5 1000 1\n").unwrap();
        let held = std::fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(Stats::load(&path).is_err());
        drop(held);
        // Kilit kalkınca bu arada biriken oturum eskisine eklenir.
        let mut fresh = Stats::default();
        fresh.record(100, 2, 500);
        let mut all = Stats::load(&path).unwrap();
        all.merge(&fresh);
        assert_eq!(all.totals(100, 1).clicks, 7);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn save_creates_the_missing_folder() {
        let dir = std::env::temp_dir().join(format!("ac-stats-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut stats = Stats::default();
        stats.record(100, 3, 500);
        stats.save(&dir.join("stats.txt")).unwrap();
        assert_eq!(
            Stats::load(&dir.join("stats.txt"))
                .unwrap()
                .totals(100, 1)
                .clicks,
            3
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
