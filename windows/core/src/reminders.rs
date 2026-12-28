use std::collections::{BTreeMap, BTreeSet};

use crate::day::{Day, Moment, Zone, minute};
use crate::id::Id;
use crate::money::Amount;
use crate::subscription::{Charge, Subscription, Told};

/// 夜间 23:00 到次日 8:30 不弹出
pub const QUIET_START: i64 = 23 * 60;
pub const QUIET_END: i64 = 8 * 60 + 30;

pub fn is_quiet(at: Moment, zone: &dyn Zone) -> bool { !(QUIET_END..QUIET_START).contains(&minute(at, zone)) }

/// 落在夜间的顺延到早上，其他时间不变
pub fn after_quiet(at: Moment, zone: &dyn Zone) -> Moment {
    if !is_quiet(at, zone) { return at; }
    let day = Day::of(at, zone);
    (if minute(at, zone) >= QUIET_START { day + 1 } else { day }).at(QUIET_END, zone)
}

/// 一条该弹出的提醒
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reminder {
    pub subscription: Id,
    pub charge: Charge,
    pub date: Moment,
    /// 提醒到哪一天了。算出来时就定下，等它送到的工夫改了提醒时间、换了时区，也不会记错
    pub reached: Option<Day>,
}

/// 系统通知已经弹过的一条：哪个订阅、哪一期、什么时候弹的
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shown {
    pub id: Id,
    pub due: Day,
    pub at: Moment,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Later {
    TwoHours,
    Tomorrow,
}

/// 什么时候提醒、提醒什么。只算，不计时，也不弹通知。
#[derive(Clone, Copy)]
pub struct Plan<'a> {
    pub remind_at: i64,
    pub quiet: bool,
    pub zone: &'a dyn Zone,
}

impl Plan<'_> {
    /// 那一天的提醒时刻。夜里不打扰时，太早的等到八点半，太晚的提前到十一点之前，总归是同一天
    fn morning(&self, day: Day) -> Moment {
        let at = match self.remind_at {
            t if !self.quiet => t,
            t if t >= QUIET_START => QUIET_START - 1,
            t => t.max(QUIET_END),
        };
        day.at(at, self.zone)
    }

    /// 某一期还没送到的提醒时刻，已经处理或正在“稍后”的不算
    fn moments(&self, s: &Subscription, charge: Charge) -> BTreeSet<Moment> {
        if s.ended.is_some() || s.handled == Some(charge.day) || s.paid == Some(charge.day) { return BTreeSet::new(); }
        let told = s.told.filter(|t| t.due == charge.day).map(|t| t.on);
        let mut out: BTreeSet<_> =
            s.leads.iter().map(|l| charge.day - *l).filter(|d| told.is_none_or(|t| *d > t)).map(|d| self.morning(d)).filter(|m| s.since.is_none_or(|since| *m > since)).collect();
        if let Some(z) = s.snooze.filter(|z| z.due == charge.day) {
            out.retain(|m| *m > z.until);
            out.insert(z.until);
        }
        out
    }

    fn reminder(&self, s: &Subscription, charge: Charge, date: Moment) -> Reminder {
        Reminder { subscription: s.id, charge, date, reached: s.leads.iter().map(|l| charge.day - *l).filter(|d| self.morning(*d) <= date).max() }
    }

    /// 现在该弹出的提醒，每个订阅最多一条。已经过了扣款日的不补。
    pub fn due(&self, all: &[Subscription], now: Moment) -> Vec<Reminder> {
        let today = Day::of(now, self.zone);
        let mut out: Vec<_> = all
            .iter()
            .filter_map(|s| {
                let charge = s.next(today);
                self.moments(s, charge).range(..=now).next_back().map(|m| self.reminder(s, charge, *m))
            })
            .collect();
        out.sort_by_key(|r| (r.charge.day, r.date));
        out
    }

    /// 该弹的里面，系统通知已经替我们弹过的。之后又到了新的提醒日，就不算
    pub fn covered(&self, due: &[Reminder], shown: &[Shown]) -> Vec<Reminder> {
        due.iter().filter(|r| shown.iter().any(|x| x.id == r.subscription && x.due == r.charge.day && x.at >= r.date)).copied().collect()
    }

    /// 送到了：记下这一期提醒到哪一天，到点的“稍后”也用掉了。日期已经改过的，旧提醒不算数。
    /// popped 是弹出来的那一天：补弹的是前几天的，当天晚些时候本来还有一条，就不用再弹了
    pub fn tell(&self, s: &mut Subscription, r: &Reminder, now: Moment, popped: Option<Day>) {
        if s.next(Day::of(now, self.zone)).day != r.charge.day { return; }
        let days = s.leads.iter().map(|l| r.charge.day - *l).filter(|d| popped.is_some_and(|p| *d <= p));
        if let Some(reached) = days.chain(r.reached).max()
            && s.told.is_none_or(|t| t.due != r.charge.day || t.on < reached)
        {
            s.told = Some(Told { due: r.charge.day, on: reached });
        }
        if s.snooze.is_some_and(|z| z.due == r.charge.day && z.until <= r.date) { s.snooze = None; }
    }

    /// 之后的提醒，按时间排好，同一时刻的放在一起。看一年多，年付的也排得进来
    pub fn upcoming(&self, all: &[Subscription], now: Moment, days: i64, limit: usize) -> Vec<(Moment, Vec<Reminder>)> {
        let today = Day::of(now, self.zone);
        let mut groups: BTreeMap<Moment, Vec<Reminder>> = BTreeMap::new();
        for s in all.iter().filter(|s| s.ended.is_none()) {
            let mut charge = s.next(today);
            while charge.day - s.longest_lead().max(0) <= today + days {
                for m in self.moments(s, charge).into_iter().filter(|m| *m > now) { groups.entry(m).or_default().push(self.reminder(s, charge, m)); }
                charge = s.charge(charge.index + 1);
            }
        }
        let mut out: Vec<_> = groups.into_iter().take(limit).collect();
        for (_, items) in &mut out { items.sort_by_key(|r| r.charge.day); }
        out
    }

    /// 下一次提醒在什么时候，隔多久的都算。paid 是试用转成正常扣款以后改用的提前天数
    pub fn next(&self, all: &[Subscription], now: Moment, paid: impl Fn(&Subscription) -> Vec<i64>) -> Option<Moment> {
        let today = Day::of(now, self.zone);
        let first = |s: &Subscription| {
            let mut charge = s.next(today);
            let regular = s.trial.then(|| Subscription { trial: false, leads: paid(s), ..s.clone() });
            let mut best: Option<Moment> = None;
            // “稍后”说的可能是再往后的一期，比如日期往回调过
            let late = s.snooze.map_or(charge.day, |z| z.due);
            loop {
                let s = regular.as_ref().filter(|_| charge.index > 0).unwrap_or(s);
                // 再往后的期次，最早的一条也比找到的晚
                if charge.day > late && best.is_some_and(|b| charge.day - s.longest_lead().max(0) > Day::of(b, self.zone)) { return best; }
                best = best.into_iter().chain(self.moments(s, charge).into_iter().find(|m| *m > now)).min();
                if best.is_none() && charge.index > 0 && charge.day >= late && s.leads.is_empty() { return None; }
                charge = s.charge(charge.index + 1);
            }
        };
        all.iter().filter(|s| s.ended.is_none()).filter_map(first).min()
    }

    /// “稍后”能选的时间。只给扣款日之前的；当天扣款的，只给当天之内的。
    pub fn later(&self, charge: Charge, now: Moment) -> Vec<(Later, Moment)> {
        let today = Day::of(now, self.zone);
        let soon = (now + 7_200).div_euclid(60) * 60;
        let options = [(Later::TwoHours, if self.quiet { after_quiet(soon, self.zone) } else { soon }), (Later::Tomorrow, self.morning(today + 1))];
        options
            .into_iter()
            .filter(|(_, at)| {
                let day = Day::of(*at, self.zone);
                day < charge.day || day == charge.day && today == charge.day
            })
            .collect()
    }
}

pub type Total = (String, Amount);

/// 各币种分开合计，不换算。美元排第一，其余按金额从大到小。
pub fn add<'a>(items: impl IntoIterator<Item = (Amount, &'a str)>) -> Vec<Total> {
    let mut sums: BTreeMap<&str, Amount> = BTreeMap::new();
    for (amount, currency) in items { *sums.entry(currency).or_default() += amount; }
    let mut out: Vec<Total> = sums.into_iter().map(|(c, a)| (c.to_owned(), a)).collect();
    out.sort_by_key(|(c, a)| (c != "USD", -*a));
    out
}

/// 从今天算到第 days - 1 天，每一笔分别计入，周付可能有四五笔。已经付过的那期不算
pub fn upcoming_total(all: &[Subscription], today: Day, days: i64) -> Vec<Total> {
    add(all.iter().filter(|s| s.ended.is_none()).flat_map(|s| {
        let first = s.coming(today).index;
        (first..).map(|k| s.charge(k)).take_while(move |c| c.day - today < days).map(|_| (s.amount, s.currency.as_str()))
    }))
}

pub fn yearly_total<'a>(all: impl IntoIterator<Item = &'a Subscription>) -> Vec<Total> { add(all.into_iter().map(|s| (s.per_year(), s.currency.as_str()))) }
