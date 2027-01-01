//! "Every other Tuesday until April": the days of an event that comes again
//! (`RRULE`, RFC 5545, 3.3.10).

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};

use super::file::{Line, Moment, Zones};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

/// "Every other Tuesday until April" (`RRULE`).
#[derive(Clone, Debug)]
pub(super) struct Rule {
    every: Every,
    interval: u32,
    pub(super) count: Option<usize>,
    pub(super) until: Option<Moment>,
    pub(super) months: Vec<u32>,
    month_days: Vec<i32>,
    year_days: Vec<i32>,
    /// With which one of the month or year, 0: all of them.
    pub(super) by_day: Vec<(i32, Weekday)>,
    positions: Vec<i32>,
    week_start: Weekday,
}

/// The days of an endless rule are looked at for so many of its periods.
const PERIODS: u32 = 20_000;

impl Rule {
    pub(super) fn of(text: &str, zones: &Zones) -> Option<Self> {
        let weekday = |name: &str| {
            let names = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
            let at = names.iter().position(|known| *known == name)?;
            Weekday::try_from(u8::try_from(at).ok()?).ok()
        };
        let mut rule = Self {
            every: Every::Day,
            interval: 1,
            count: None,
            until: None,
            months: Vec::new(),
            month_days: Vec::new(),
            year_days: Vec::new(),
            by_day: Vec::new(),
            positions: Vec::new(),
            week_start: Weekday::Mon,
        };
        let mut every = None;
        for part in text.trim().split(';') {
            let Some((name, value)) = part.split_once('=') else {
                continue;
            };
            let value = value.trim().to_ascii_uppercase();
            let numbers = |most: i32| -> Vec<i32> {
                let numbers = value.split(',').filter_map(|n| n.trim().parse().ok());
                numbers
                    .filter(|n: &i32| *n != 0 && n.abs() <= most)
                    .collect()
            };
            match name.trim().to_ascii_uppercase().as_str() {
                "FREQ" => {
                    every = match value.as_str() {
                        "DAILY" => Some(Every::Day),
                        "WEEKLY" => Some(Every::Week),
                        "MONTHLY" => Some(Every::Month),
                        "YEARLY" => Some(Every::Year),
                        _ => return None,
                    }
                }
                "INTERVAL" => {
                    rule.interval = value.parse().ok().filter(|n| (1..=1_000).contains(n))?;
                }
                "COUNT" => rule.count = value.parse().ok(),
                "UNTIL" => {
                    let line = Line {
                        name: "UNTIL",
                        about: Vec::new(),
                        value: "",
                    };
                    rule.until = Moment::of(&line, &value, zones);
                }
                "BYMONTH" => {
                    let months = numbers(12).into_iter().filter(|month| *month > 0);
                    rule.months = months.map(i32::unsigned_abs).collect();
                }
                "BYMONTHDAY" => rule.month_days = numbers(31),
                "BYYEARDAY" => rule.year_days = numbers(366),
                "BYSETPOS" => rule.positions = numbers(366),
                "BYDAY" => {
                    for day in value.split(',') {
                        let day = day.trim();
                        let at = day.len().checked_sub(2)?;
                        let (which, day) = (day.get(..at)?, weekday(day.get(at..)?)?);
                        let which = match which {
                            "" => 0,
                            which => which.parse().ok().filter(|n: &i32| n.abs() <= 53)?,
                        };
                        rule.by_day.push((which, day));
                    }
                }
                "WKST" => rule.week_start = weekday(&value)?,
                "BYWEEKNO" => return None,
                _ => {}
            }
        }
        rule.every = every?;
        Some(rule)
    }

    /// The days on which it comes, between `from` and `to`; `first` is the
    /// one it begins with, whatever the rule says.
    pub(super) fn days(&self, first: NaiveDate, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        // Without a number of times nobody has to count those that are over.
        let skip = match self.count {
            Some(_) => 0,
            None => self.periods(first, from).saturating_sub(1),
        };
        let mut found = Vec::new();
        let mut count = 0;
        if first >= from && first <= to {
            found.push(first);
        }
        for number in skip..skip.saturating_add(PERIODS) {
            let Some((begins, mut days)) = self.period(first, number) else {
                break;
            };
            if begins > to {
                break;
            }
            days.sort_unstable();
            days.dedup();
            if !self.positions.is_empty() {
                let length = days.len();
                let at = self.positions.iter().filter_map(|position| {
                    let position = isize::try_from(*position).ok()?;
                    match position > 0 {
                        true => days.get(position.unsigned_abs() - 1),
                        false => days.get(length.checked_sub(position.unsigned_abs())?),
                    }
                });
                let mut chosen: Vec<_> = at.copied().collect();
                chosen.sort_unstable();
                chosen.dedup();
                days = chosen;
            }
            for day in days.into_iter().filter(|day| *day >= first) {
                // (The first one counts, also when the rule has other days.)
                if count == 0 && skip == 0 && day > first {
                    count = 1;
                }
                count += 1;
                if self.count.is_some_and(|most| count > most) || day > to {
                    return found;
                }
                if day >= from && day != first {
                    found.push(day);
                }
            }
        }
        found
    }

    /// How many periods lie between two days.
    fn periods(&self, first: NaiveDate, until: NaiveDate) -> u32 {
        let days = (until - first).num_days();
        let months = i64::from(until.year() - first.year()) * 12 + i64::from(until.month())
            - i64::from(first.month());
        let whole = match self.every {
            Every::Day => days,
            Every::Week => days / 7,
            Every::Month => months,
            Every::Year => i64::from(until.year() - first.year()),
        };
        u32::try_from(whole / i64::from(self.interval)).unwrap_or(0)
    }

    /// The beginning of a period and the days that the rule has in it.
    fn period(&self, first: NaiveDate, number: u32) -> Option<(NaiveDate, Vec<NaiveDate>)> {
        let steps = number.checked_mul(self.interval)?;
        match self.every {
            Every::Day => {
                let day = first.checked_add_days(Days::new(steps.into()))?;
                let fits = self.is_month(day)
                    && (self.month_days.is_empty() || self.is_month_day(day))
                    && (self.by_day.is_empty() || self.is_weekday(day));
                Some((day, fits.then_some(day).into_iter().collect()))
            }
            Every::Week => {
                let back = first.weekday().days_since(self.week_start);
                let monday = first.checked_sub_days(Days::new(back.into()))?;
                let begins = monday.checked_add_days(Days::new(u64::from(steps) * 7))?;
                let days = (0..7).filter_map(|n| begins.checked_add_days(Days::new(n)));
                let days = days.filter(|day| {
                    let same = match self.by_day.is_empty() {
                        true => day.weekday() == first.weekday(),
                        false => self.is_weekday(*day),
                    };
                    same && self.is_month(*day)
                });
                Some((begins, days.collect()))
            }
            Every::Month => {
                let begins = first.with_day(1)?.checked_add_months(Months::new(steps))?;
                let days = match self.is_month(begins) {
                    true => self.in_month(begins, first),
                    false => Vec::new(),
                };
                Some((begins, days))
            }
            Every::Year => {
                let year = first.year().checked_add(i32::try_from(steps).ok()?)?;
                let begins = NaiveDate::from_ymd_opt(year, 1, 1)?;
                Some((begins, self.in_year(begins, first)))
            }
        }
    }

    fn is_month(&self, day: NaiveDate) -> bool {
        self.months.is_empty() || self.months.contains(&day.month())
    }

    fn is_weekday(&self, day: NaiveDate) -> bool {
        self.by_day.iter().any(|(_, known)| *known == day.weekday())
    }

    /// "The 13th", "the last day" (-1).
    fn is_month_day(&self, day: NaiveDate) -> bool {
        let length = i32::try_from(days_of_month(day)).unwrap_or(31);
        let own = i32::try_from(day.day()).unwrap_or(0);
        let mut known = self.month_days.iter();
        known.any(|known| *known == own || *known == own - length - 1)
    }

    fn in_month(&self, begins: NaiveDate, first: NaiveDate) -> Vec<NaiveDate> {
        let days = (1..=days_of_month(begins)).filter_map(|day| begins.with_day(day));
        let all: Vec<NaiveDate> = days.collect();
        if self.month_days.is_empty() && self.by_day.is_empty() {
            return all
                .into_iter()
                .filter(|day| day.day() == first.day())
                .collect();
        }
        let of_month = |day: &NaiveDate| self.month_days.is_empty() || self.is_month_day(*day);
        let of_week = |day: &NaiveDate| self.by_day.is_empty() || self.is_that(*day, &all);
        let fits = all.iter().filter(|day| of_month(day) && of_week(day));
        fits.copied().collect()
    }

    /// "The second Tuesday", "the last Friday" of these days.
    fn is_that(&self, day: NaiveDate, all: &[NaiveDate]) -> bool {
        let same = || all.iter().filter(|other| other.weekday() == day.weekday());
        self.by_day.iter().any(|(which, weekday)| {
            if *weekday != day.weekday() {
                return false;
            }
            let at = match which {
                0 => return true,
                1.. => same().nth(which.unsigned_abs() as usize - 1),
                _ => same().rev().nth(which.unsigned_abs() as usize - 1),
            };
            at == Some(&day)
        })
    }

    fn in_year(&self, begins: NaiveDate, first: NaiveDate) -> Vec<NaiveDate> {
        let year = begins.year();
        let length = if begins.leap_year() { 366 } else { 365 };
        if !self.year_days.is_empty() {
            let days = self.year_days.iter().filter_map(|day| {
                let day = if *day < 0 { length + 1 + day } else { *day };
                NaiveDate::from_yo_opt(year, u32::try_from(day).ok()?)
            });
            return days.filter(|day| self.is_month(*day)).collect();
        }
        let months = |months: &[u32]| -> Vec<NaiveDate> {
            let begin = months.iter().filter_map(|month| begins.with_month(*month));
            begin
                .flat_map(|month| self.in_month(month, first))
                .collect()
        };
        if !self.months.is_empty() {
            return months(&self.months);
        }
        if !self.month_days.is_empty() {
            return months(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        }
        if self.by_day.is_empty() {
            // (The 29th of February comes every four years.)
            return first.with_year(year).into_iter().collect();
        }
        let all: Vec<NaiveDate> = begins.iter_days().take(length as usize).collect();
        let fits = all.iter().filter(|day| self.is_that(**day, &all));
        fits.copied().collect()
    }
}

fn days_of_month(day: NaiveDate) -> u32 {
    let next = day
        .with_day(1)
        .and_then(|day| day.checked_add_months(Months::new(1)));
    next.and_then(|next| next.pred_opt())
        .map_or(28, |last| last.day())
}
