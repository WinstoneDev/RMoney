//! Calendrier grégorien proleptique minimal.
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i16,
    month: u8,
    day: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateOrder {
    Dmy,
    Mdy,
    Ymd,
}

/// Mois civil, utilisé comme clé de budget.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    year: i16,
    month: u8,
}

fn days_in_month(year: i16, month: u8) -> u8 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        if !(1900..=2200).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        let (y, m) = (year as i16, month as u8);
        (1..=u32::from(days_in_month(y, m)))
            .contains(&day)
            .then_some(Self {
                year: y,
                month: m,
                day: day as u8,
            })
    }

    /// Format ISO strict `AAAA-MM-JJ`, utilisé pour la persistance.
    pub fn iso(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        (b.len() == 10 && b[4] == b'-' && b[7] == b'-').then_some(())?;
        Self::parse(s, DateOrder::Ymd)
    }

    pub fn parse(raw: &str, order: DateOrder) -> Option<Self> {
        let raw = raw.trim();
        let sep = raw.chars().find(|c| !c.is_ascii_digit())?;
        if !matches!(sep, '/' | '-' | '.') {
            return None;
        }
        let mut parts = raw.split(sep);
        let p = [parts.next()?, parts.next()?, parts.next()?];
        if parts.next().is_some()
            || p.iter()
                .any(|x| x.is_empty() || x.len() > 4 || !x.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        let (y, m, d) = match order {
            DateOrder::Dmy => (p[2], p[1], p[0]),
            DateOrder::Mdy => (p[2], p[0], p[1]),
            DateOrder::Ymd => (p[0], p[1], p[2]),
        };
        if m.len() > 2 || d.len() > 2 {
            return None;
        }
        let year: i32 = match y.len() {
            4 => y.parse().ok()?,
            2 if order != DateOrder::Ymd => 2000 + y.parse::<i32>().ok()?,
            _ => return None,
        };
        Self::new(year, m.parse().ok()?, d.parse().ok()?)
    }

    pub fn day(self) -> u8 {
        self.day
    }
    pub fn month(self) -> Month {
        Month {
            year: self.year,
            month: self.month,
        }
    }

    /// Jours depuis 1970-01-01.
    pub fn days(self) -> i32 {
        let y = i32::from(self.year) - i32::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let mp = (i32::from(self.month) + 9) % 12;
        let doy = (153 * mp + 2) / 5 + i32::from(self.day) - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    fn from_days(days: i32) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Self {
            year: (yoe + era * 400 + i32::from(month <= 2)) as i16,
            month: month as u8,
            day: (doy - (153 * mp + 2) / 5 + 1) as u8,
        }
    }

    pub fn add_days(self, n: i32) -> Self {
        Self::from_days(self.days() + n)
    }

    /// Le 31 janvier plus un mois donne le dernier jour de février.
    pub fn add_months(self, n: i32) -> Self {
        let m = self.month().plus(n);
        Self {
            year: m.year,
            month: m.month,
            day: self.day.min(days_in_month(m.year, m.month)),
        }
    }
}

impl Month {
    pub fn iso(s: &str) -> Option<Self> {
        (s.len() == 7).then_some(())?;
        Date::iso(&format!("{s}-01")).map(Date::month)
    }
    pub fn first(self) -> Date {
        Date {
            year: self.year,
            month: self.month,
            day: 1,
        }
    }
    pub fn last(self) -> Date {
        Date {
            year: self.year,
            month: self.month,
            day: days_in_month(self.year, self.month),
        }
    }
    fn index(self) -> i32 {
        i32::from(self.year) * 12 + i32::from(self.month) - 1
    }
    pub fn plus(self, n: i32) -> Self {
        let i = self.index() + n;
        Self {
            year: i.div_euclid(12) as i16,
            month: i.rem_euclid(12) as u8 + 1,
        }
    }
    /// Nombre de mois de `self` à `other`.
    pub fn until(self, other: Self) -> i32 {
        other.index() - self.index()
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}
impl fmt::Debug for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}
impl fmt::Debug for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
