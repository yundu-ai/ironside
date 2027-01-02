//! Proleptic Gregorian [`SimpleDate`] value type with pure-Rust calendar arithmetic.

/// Calendar date `(year, month, day)` with leap-year, weekday, month-stepping, and ISO helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimpleDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl SimpleDate {
    /// Creates a valid [`SimpleDate`], clamping `month` to `1..=12` and `day` to the month length.
    pub fn new(year: i32, month: u8, day: u8) -> Self {
        let month = month.clamp(1, 12);
        let max_day = Self::days_in_month(year, month);
        Self {
            year,
            month,
            day: day.clamp(1, max_day),
        }
    }

    pub const fn is_leap_year(year: i32) -> bool {
        (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
    }

    pub const fn days_in_month(year: i32, month: u8) -> u8 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                if Self::is_leap_year(year) {
                    29
                } else {
                    28
                }
            }
            _ => 30,
        }
    }

    /// Day of week via Sakamoto's algorithm (`0` = Sunday .. `6` = Saturday).
    pub const fn day_of_week(&self) -> u8 {
        const TABLE: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let m = if self.month < 1 {
            1
        } else if self.month > 12 {
            12
        } else {
            self.month
        };
        let y = if m < 3 { self.year - 1 } else { self.year };
        let d = self.day as i32;
        let raw = y + y.div_euclid(4) - y.div_euclid(100)
            + y.div_euclid(400)
            + TABLE[(m - 1) as usize]
            + d;
        raw.rem_euclid(7) as u8
    }

    /// Formats the date as an ISO-8601 `"YYYY-MM-DD"` string.
    pub fn format_iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Moves back one calendar month, clamping `day` to the target month's length.
    pub fn prev_month(&self) -> Self {
        let (year, month) = if self.month <= 1 {
            (self.year - 1, 12)
        } else {
            (self.year, self.month - 1)
        };
        Self::new(year, month, self.day)
    }

    /// Moves forward one calendar month, clamping `day` to the target month's length.
    pub fn next_month(&self) -> Self {
        let (year, month) = if self.month >= 12 {
            (self.year + 1, 1)
        } else {
            (self.year, self.month + 1)
        };
        Self::new(year, month, self.day)
    }

    /// Steps forward or backward by `delta` days across month and year boundaries.
    pub fn add_days(&self, delta: i32) -> Self {
        let mut year = self.year;
        let mut month = self.month.clamp(1, 12);
        let mut day = self.day as i32 + delta;

        while day > Self::days_in_month(year, month) as i32 {
            day -= Self::days_in_month(year, month) as i32;
            if month == 12 {
                month = 1;
                year += 1;
            } else {
                month += 1;
            }
        }
        while day < 1 {
            if month == 1 {
                month = 12;
                year -= 1;
            } else {
                month -= 1;
            }
            day += Self::days_in_month(year, month) as i32;
        }
        Self::new(year, month, day as u8)
    }

    pub const fn month_name(month: u8) -> &'static str {
        match month {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            12 => "December",
            _ => "Unknown",
        }
    }
}
