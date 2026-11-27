//! The height of the inline area: `[ui] height` and `--height`
//! (docs/design.md §2, §9.5).

use std::str::FromStr;

/// How many terminal rows the inline area takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Height {
    /// A fixed number of rows.
    Rows(u16),
    /// A share of the terminal's rows, 1 to 100.
    Percent(u8),
}

impl Default for Height {
    fn default() -> Self {
        Height::Percent(50)
    }
}

impl Height {
    /// The rows this height asks for on a terminal of `screen_rows` rows,
    /// before any minimum or maximum is applied.
    pub fn rows(self, screen_rows: u16) -> u16 {
        match self {
            Height::Rows(rows) => rows,
            Height::Percent(pct) => {
                let rows = u32::from(screen_rows) * u32::from(pct) / 100;
                u16::try_from(rows).unwrap_or(u16::MAX)
            }
        }
    }

    /// Read a height from `config.toml`: a whole number of rows, or a
    /// string of rows or a percentage.
    pub(super) fn from_item(item: &toml_edit::Item) -> Option<Height> {
        match item.as_integer() {
            Some(rows) => u16::try_from(rows)
                .ok()
                .filter(|&r| r > 0)
                .map(Height::Rows),
            None => item.as_str()?.parse().ok(),
        }
    }
}

impl FromStr for Height {
    type Err = String;

    /// `20` is 20 rows and `40%` is 40 percent of the terminal.
    fn from_str(text: &str) -> Result<Height, String> {
        let bad = || format!("{text:?} is not a row count like 20 or a percentage like 40%");
        let text = text.trim();
        match text.strip_suffix('%') {
            Some(pct) => pct
                .parse::<u8>()
                .ok()
                .filter(|p| (1..=100).contains(p))
                .map(Height::Percent)
                .ok_or_else(bad),
            None => text
                .parse::<u16>()
                .ok()
                .filter(|&r| r > 0)
                .map(Height::Rows)
                .ok_or_else(bad),
        }
    }
}
