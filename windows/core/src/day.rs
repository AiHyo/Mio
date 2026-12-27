use std::ops::{Add, Sub};

/// 从 1970-01-01 零点（格林尼治）数起的秒数
pub type Moment = i64;

/// 某个时刻，当地的钟比格林尼治快多少秒
pub trait Zone {
    fn offset(&self, at: Moment) -> i64;
}
impl<F: Fn(Moment) -> i64> Zone for F {
    fn offset(&self, at: Moment) -> i64 { self(at) }
}
pub const GMT: fn(Moment) -> i64 = |_| 0;

/// 日历上的一天，不带时区。只是一个从 1970-01-01 数起的整数，比较和加减都很便宜。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Day(pub i64);

pub struct Parts {
    pub year: i64,
    pub month: i64,
    pub day: i64,
}

impl Day {
    pub fn new(year: i64, month: i64, day: i64) -> Self {
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
        Self(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
    }

    /// 某个时刻在某个时区里是哪一天
    pub fn of(at: Moment, zone: &dyn Zone) -> Self { Self((at + zone.offset(at)).div_euclid(86_400)) }

    pub fn parse(iso: &str) -> Option<Self> {
        let p: Vec<i64> = iso.split('-').filter_map(|x| x.parse().ok()).collect();
        let [y, m, d] = p[..] else { return None };
        ((1..=9999).contains(&y) && (1..=12).contains(&m) && (1..=Self::length(m, y)).contains(&d)).then(|| Self::new(y, m, d))
    }

    pub fn parts(self) -> Parts {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Parts { year: yoe + era * 400 + i64::from(month <= 2), month, day: doy - (153 * mp + 2) / 5 + 1 }
    }

    /// 0 是周日
    pub fn weekday(self) -> i64 { (self.0 + 4).rem_euclid(7) }

    pub fn iso(self) -> String {
        let p = self.parts();
        format!("{:04}-{:02}-{:02}", p.year, p.month, p.day)
    }

    pub fn length(month: i64, year: i64) -> i64 {
        match month {
            2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    /// 日子超出当月时取当月最后一天
    pub fn clamped(year: i64, month: i64, day: i64) -> Self {
        let (y, m) = (year + (month - 1).div_euclid(12), (month - 1).rem_euclid(12) + 1);
        Self::new(y, m, day.min(Self::length(m, y)))
    }

    pub fn adding_months(self, months: i64) -> Self {
        let p = self.parts();
        Self::clamped(p.year, p.month + months, p.day)
    }

    /// 这一天的某个钟点对应的时刻。minute 从零点数起。
    /// 夏令时开始那天有一小时不存在，落在里面的往后顺延，不会提前。
    pub fn at(self, minute: i64, zone: &dyn Zone) -> Moment {
        let wall = self.0 * 86_400 + minute * 60;
        let first = wall - zone.offset(wall);
        let second = wall - zone.offset(first);
        if zone.offset(second) == zone.offset(first) { second } else { first.max(second) }
    }
}

impl Add<i64> for Day {
    type Output = Self;
    fn add(self, n: i64) -> Self { Self(self.0 + n) }
}
impl Sub<i64> for Day {
    type Output = Self;
    fn sub(self, n: i64) -> Self { Self(self.0 - n) }
}
impl Sub for Day {
    type Output = i64;
    fn sub(self, other: Self) -> i64 { self.0 - other.0 }
}

/// 当地时间从零点起的分钟数
pub fn minute(at: Moment, zone: &dyn Zone) -> i64 { (at + zone.offset(at)).rem_euclid(86_400) / 60 }

/// 存进文件的写法，和 Mac 版一样：2026-12-27T05:00:00Z
pub fn stamp(at: Moment) -> String {
    let (day, rest) = (Day(at.div_euclid(86_400)), at.rem_euclid(86_400));
    format!("{}T{:02}:{:02}:{:02}Z", day.iso(), rest / 3600, rest / 60 % 60, rest % 60)
}

pub fn read_stamp(text: &str) -> Option<Moment> {
    let (day, clock) = text.strip_suffix('Z')?.split_once('T')?;
    let c: Vec<i64> = clock.split(':').map(|x| x.split('.').next()?.parse().ok()).collect::<Option<_>>()?;
    let [h, m, s] = c[..] else { return None };
    ((0..24).contains(&h) && (0..60).contains(&m) && (0..=60).contains(&s)).then_some(())?;
    Some(Day::parse(day)?.0 * 86_400 + h * 3600 + m * 60 + s)
}
