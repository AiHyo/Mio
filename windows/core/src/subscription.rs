use crate::day::{Day, GMT, Moment};
use crate::icu::trim;
use crate::id::Id;
use crate::money::Amount;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Unit {
    Week,
    Month,
    Year,
}

/// 多久扣一次
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Cycle {
    pub count: i64,
    pub unit: Unit,
}

impl Cycle {
    pub const WEEKLY: Self = Self { count: 1, unit: Unit::Week };
    pub const MONTHLY: Self = Self { count: 1, unit: Unit::Month };
    pub const QUARTERLY: Self = Self { count: 3, unit: Unit::Month };
    pub const HALF_YEARLY: Self = Self { count: 6, unit: Unit::Month };
    pub const YEARLY: Self = Self { count: 1, unit: Unit::Year };
    pub const PRESETS: [Self; 4] = [Self::MONTHLY, Self::QUARTERLY, Self::HALF_YEARLY, Self::YEARLY];

    pub fn new(count: i64, unit: Unit) -> Self { Self { count: count.max(1), unit } }

    /// 第几期的日子。始终从最初的日期推算，所以 1 月 31 日之后是 2 月 28 日，再下一期回到 3 月 31 日。
    /// month_day 是用户最初选的几号，当月没有这一天时才取月底。
    pub fn day(self, index: i64, from: Day, month_day: Option<i64>) -> Day {
        if self.unit == Unit::Week { return from + index * self.count * 7; }
        let p = from.parts();
        Day::clamped(p.year, p.month + index * self.count * if self.unit == Unit::Year { 12 } else { 1 }, month_day.unwrap_or(p.day))
    }

    pub fn shortest_days(self) -> i64 {
        self.count
            * match self.unit {
                Unit::Week => 7,
                Unit::Month => 28,
                Unit::Year => 365,
            }
    }

    pub fn per_year(self, amount: Amount) -> Amount {
        let times = match self.unit {
            Unit::Week => 52,
            Unit::Month => 12,
            Unit::Year => 1,
        };
        amount.scaled(times, self.count)
    }

    /// 设置里默认提前天数用的键
    pub fn key(self) -> &'static str {
        match self {
            Self::MONTHLY => "month",
            Self::QUARTERLY => "quarter",
            Self::HALF_YEARLY => "half",
            Self::YEARLY => "year",
            _ => "other",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Snooze {
    pub due: Day,
    pub until: Moment,
}

/// 某一期已经提醒到哪一天。按日历日记，换时区、改时钟都不会重复，也不会漏。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Told {
    pub due: Day,
    pub on: Day,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Subscription {
    pub id: Id,
    pub name: String,
    /// 内置图标的键
    pub icon: Option<String>,
    pub amount: Amount,
    pub currency: String,
    pub cycle: Cycle,
    /// 用户填的那个扣款日，之后每一期都从它推算
    pub anchor: Day,
    /// 最初选的是几号。只有改过周期、起点落在被截短的月底时才需要另外记。
    pub month_day: Option<i64>,
    /// 试用中：anchor 既是试用到期日，也是首次扣款日
    pub trial: bool,
    /// 提前几天提醒
    pub leads: Vec<i64>,
    /// 用哪张卡付
    pub card: Option<Id>,
    pub group: String,
    /// 点过“知道了”的那一期
    pub handled: Option<Day>,
    /// 已经付过钱的那一期：不再提醒，也不再算进合计
    pub paid: Option<Day>,
    pub snooze: Option<Snooze>,
    pub told: Option<Told>,
    /// 标记为已退订的日期
    pub ended: Option<Day>,
    /// 新建、改日期或重新启用的时间。更早的提醒不补发。
    pub since: Option<Moment>,
}

/// 某一期扣款
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Charge {
    pub index: i64,
    pub day: Day,
    /// 这一天是试用到期，而不是普通续费
    pub trial_end: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// 该处理了，标红
    Due(Charge),
    /// 还没到提醒的日子
    Waiting(Charge),
    /// 这一期点过“知道了”
    Handled(Charge),
    /// 这一期已经付过钱，等的是下一期
    Paid(Charge, Charge),
    /// 过了预计扣款日还没处理，保留 7 天
    Passed(Charge, Charge),
    Ended(Day),
}

impl Status {
    pub fn charge(self) -> Option<Charge> {
        match self {
            Self::Due(c) | Self::Waiting(c) | Self::Handled(c) | Self::Paid(_, c) | Self::Passed(_, c) => Some(c),
            Self::Ended(_) => None,
        }
    }
    pub fn is_due(self) -> bool { matches!(self, Self::Due(_)) }
}

pub const PASSED_DAYS: i64 = 7;

impl Subscription {
    pub fn new(name: &str, amount: Amount, currency: &str, cycle: Cycle, anchor: Day, leads: Vec<i64>) -> Self {
        Self {
            id: Id::new(),
            name: name.into(),
            icon: None,
            amount,
            currency: currency.into(),
            cycle,
            anchor,
            month_day: None,
            trial: false,
            leads,
            card: None,
            group: String::new(),
            handled: None,
            paid: None,
            snooze: None,
            told: None,
            ended: None,
            since: None,
        }
    }

    pub fn charge(&self, index: i64) -> Charge { Charge { index, day: self.cycle.day(index, self.anchor, self.month_day), trial_end: self.trial && index == 0 } }

    /// 第一个不早于某天的扣款日
    pub fn next(&self, from: Day) -> Charge {
        if self.anchor >= from { return self.charge(0); }
        // 先估一个不会超过的期数，再往后数一两步
        let longest = self.cycle.count
            * match self.cycle.unit {
                Unit::Week => 7,
                Unit::Month => 31,
                Unit::Year => 366,
            };
        let mut k = (from - self.anchor) / longest;
        while self.charge(k).day < from { k += 1; }
        self.charge(k)
    }

    /// 下一次要付的。这一期付过了，就是再下一期
    pub fn coming(&self, today: Day) -> Charge {
        let next = self.next(today);
        if Some(next.day) == self.paid { self.charge(next.index + 1) } else { next }
    }

    /// 现在能标成“已付”的那一期。离扣款还远的不给标：人说的多半是刚过去的那一期，标错了，下一期就漏提醒。
    /// 上一期刚标过的，等到该提醒了、或者就在扣款当天，才问下一期。due 是提醒上写明的那一期，只认它，不看远近
    pub fn payable(&self, today: Day, due: Option<Day>) -> Option<Charge> {
        let status = self.status(today);
        let charge = match status {
            Status::Passed(last, _) => Some(last),
            Status::Due(c) | Status::Handled(c) | Status::Waiting(c) => {
                let near = c.day - today <= 30.min(self.cycle.shortest_days() / 2);
                (!c.trial_end && (due.is_some() || near && (status.is_due() || c.day == today || self.settled(today).is_none()))).then_some(c)
            }
            Status::Paid(..) | Status::Ended(_) => None,
        };
        if due.is_none() || due == charge.map(|c| c.day) { charge } else { None }
    }

    /// 已经标成“已付”、还能撤销的那一期：就是这一期，或者刚过去七天之内的
    pub fn settled(&self, today: Day) -> Option<Charge> {
        let paid = self.paid.filter(|_| self.ended.is_none())?;
        let next = self.next(today);
        if next.day == paid { return Some(next); }
        if next.index == 0 || today - paid > PASSED_DAYS { return None; }
        Some(self.charge(next.index - 1)).filter(|last| last.day == paid)
    }

    /// 约好的“稍后”先留着：付过了就不会再响，万一撤销，还照原来的提醒
    pub fn pay(&mut self, charge: Charge) { self.paid = Some(charge.day); }

    pub fn longest_lead(&self) -> i64 { self.leads.iter().copied().max().unwrap_or(-1) }

    pub fn status(&self, today: Day) -> Status {
        if let Some(day) = self.ended { return Status::Ended(day); }
        let next = self.next(today);
        if Some(next.day) == self.paid { return Status::Paid(next, self.charge(next.index + 1)); }
        if Some(next.day) == self.handled { return Status::Handled(next); }
        if next.day - today <= self.longest_lead() { return Status::Due(next); }
        if next.index > 0 && !self.leads.is_empty() {
            let last = self.charge(next.index - 1);
            let begun = self.since.is_none_or(|s| last.day >= Day::of(s, &GMT) - 1);
            if Some(last.day) != self.handled && Some(last.day) != self.paid && today - last.day <= PASSED_DAYS && begun { return Status::Passed(last, next); }
        }
        Status::Waiting(next)
    }

    pub fn per_year(&self) -> Amount { self.cycle.per_year(self.amount) }

    /// 提前天数必须小于扣款间隔，这样同一时间只有一期待处理
    pub fn allows(&self, lead: i64) -> bool { lead < self.cycle.shortest_days() }

    pub fn is_complete(&self) -> bool { !trim(&self.name).is_empty() && self.amount.is_positive() }

    /// 改了日期：从新日期重新推算，旧的确认和稍后都作废
    pub fn set_date(&mut self, day: Day, now: Moment) {
        (self.anchor, self.month_day, self.paid) = (day, None, None);
        self.restart(now);
    }

    /// 改了周期：下一次扣款日不变，从那天开始按新周期走
    pub fn set_cycle(&mut self, new: Cycle, today: Day, now: Moment) {
        self.rebase(today);
        self.cycle = new;
        self.leads.retain(|l| *l < new.shortest_days());
        self.paid = None;
        self.restart(now);
    }

    /// 打开试用后，下一个日期就是试用到期日
    pub fn set_trial(&mut self, on: bool, today: Day, now: Moment) {
        self.rebase(today);
        (self.trial, self.paid) = (on, None);
        self.restart(now);
    }

    /// 重新启用：过去的扣款日顺延到下一个未来的日期
    pub fn revive(&mut self, now: Moment) {
        self.ended = None;
        self.restart(now);
    }

    /// 试用早就转成正常扣款了：当普通订阅看。提醒天数还是试用默认值的，换成 paid。
    /// 刚过扣款日的 7 天里还要显示“已过预计扣款日”，先不动。日期始终不改，电脑的时钟一时走错，也不会丢了原来的日子。
    pub fn graduate(&mut self, today: Day, trial_leads: &[i64], paid: Vec<i64>) -> bool {
        if !self.trial || self.ended.is_some() || self.next(today).index == 0 || matches!(self.status(today), Status::Passed(..)) { return false; }
        self.trial = false;
        if self.leads == trial_leads { self.leads = paid; }
        true
    }

    /// 把起点挪到下一次扣款日，同时记住最初选的是几号。按周算的没有“几号”，以下一次的日子为准
    fn rebase(&mut self, today: Day) {
        let next = self.coming(today);
        if next.index == 0 { return; }
        let day = next.day.parts().day;
        let original = if self.cycle.unit == Unit::Week { day } else { self.month_day.unwrap_or_else(|| self.anchor.parts().day) };
        self.anchor = next.day;
        self.month_day = (original != day).then_some(original);
        self.trial = false;
    }

    fn restart(&mut self, now: Moment) { (self.handled, self.snooze, self.told, self.since) = (None, None, None, Some(now)); }
}
