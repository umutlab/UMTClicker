pub const MIN_CPS: f64 = 0.1;
pub const MAX_CPS: f64 = 300.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cps {
    pub value: f64,
    pub clamped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpsError {
    Empty,
    Invalid,
    TooLow,
}

/// Kullanıcının yazdığı metni CPS değerine çevirir; `18,9` ve `18.9` kabul edilir.
pub fn parse_cps(text: &str) -> Result<Cps, CpsError> {
    parse_rate(text, false)
}

/// Dakikalık girişi saniyeliğe çevirerek okur.
pub fn parse_rate(text: &str, per_minute: bool) -> Result<Cps, CpsError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(CpsError::Empty);
    }
    let plain = text
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ',');
    if !plain {
        return Err(CpsError::Invalid);
    }
    let typed: f64 = text
        .replace(',', ".")
        .parse()
        .map_err(|_| CpsError::Invalid)?;
    let value = if per_minute { typed / 60.0 } else { typed };
    if value < MIN_CPS {
        return Err(CpsError::TooLow);
    }
    Ok(Cps {
        value: value.min(MAX_CPS),
        clamped: value > MAX_CPS,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_comma_and_dot() {
        assert_eq!(parse_cps("18,9").unwrap().value, 18.9);
        assert_eq!(parse_cps(" 18.9 ").unwrap().value, 18.9);
    }

    #[test]
    fn clamps_above_max() {
        let c = parse_cps("5000").unwrap();
        assert!(c.clamped && c.value == 300.0);
        assert!(!parse_cps("300").unwrap().clamped);
    }

    #[test]
    fn rejects_empty_and_too_low() {
        assert_eq!(parse_cps("  ").err(), Some(CpsError::Empty));
        assert_eq!(parse_cps("0.05").err(), Some(CpsError::TooLow));
        assert_eq!(parse_cps("0").err(), Some(CpsError::TooLow));
    }

    #[test]
    fn per_minute_input_is_stored_per_second() {
        assert_eq!(parse_rate("600", true).unwrap().value, 10.0);
        assert_eq!(parse_rate("6", true).unwrap().value, 0.1);
        let fast = parse_rate("999999", true).unwrap();
        assert!(fast.clamped && fast.value == 300.0);
        assert_eq!(parse_rate("5", true).err(), Some(CpsError::TooLow));
    }

    #[test]
    fn rejects_non_plain_numbers() {
        for s in [
            "-5", "+5", "1e3", "nan", "inf", "1,2,3", "1.2,3", "abc", ".",
        ] {
            assert_eq!(parse_cps(s).err(), Some(CpsError::Invalid), "{s}");
        }
    }
}
