//! 和 Mac 版的 RulesTests.swift 一一对应
use mio_core::database::Settings;
use mio_core::day::{Day, GMT, Moment, minute};
use mio_core::money::{self, Amount};
use mio_core::reminders::{Later, Plan, Shown, add, after_quiet, upcoming_total, yearly_total};
use mio_core::subscription::{Charge, Cycle, PASSED_DAYS, Snooze, Status, Subscription, Told, Unit};

const SHANGHAI: fn(Moment) -> i64 = |_| 8 * 3600;
const TOKYO: fn(Moment) -> i64 = |_| 9 * 3600;
/// 2027-03-14 拨快一小时，2027-11-07 拨慢一小时
const NEW_YORK: fn(Moment) -> i64 = |t| if (1_805_007_600..1_825_567_200).contains(&t) { -4 * 3600 } else { -5 * 3600 };
/// 2027-03-28 拨快一小时
const LONDON: fn(Moment) -> i64 = |t| if (1_806_195_600..1_824_944_400).contains(&t) { 3600 } else { 0 };
const PLAN: Plan = Plan { remind_at: 540, quiet: true, zone: &SHANGHAI };
const TODAY: Day = Day(20811);

fn day(text: &str) -> Day { Day::parse(text).unwrap() }
fn dec(n: i64) -> Day { Day::new(2026, 12, n) }
fn at(d: Day, h: i64, m: i64) -> Moment { d.at(h * 60 + m, &SHANGHAI) }
fn priced(name: &str, amount: &str, currency: &str, cycle: Cycle, d: Day) -> Subscription { Subscription::new(name, Amount::read(amount).unwrap(), currency, cycle, d, vec![3, 1]) }
fn paid_every(cycle: Cycle, d: Day) -> Subscription { priced("测试", "10", "USD", cycle, d) }
fn sub(d: Day) -> Subscription { paid_every(Cycle::MONTHLY, d) }
fn with(d: Day, leads: &[i64]) -> Subscription { Subscription { leads: leads.to_vec(), ..sub(d) } }
fn usd(n: i64) -> (String, Amount) { ("USD".into(), n.into()) }
fn days(s: &Subscription, n: i64) -> Vec<String> { (0..n).map(|k| s.charge(k).day.iso()).collect() }

mod 日期 {
    use super::*;

    #[test]
    fn 每一天都接得上() {
        assert_eq!(TODAY, dec(24));
        assert!(Day::new(1970, 1, 1).0 == 0 && Day::new(2000, 3, 1).0 == 11_017 && dec(24).weekday() == 4);
        for n in -40_000..60_000 {
            let (d, p, next) = (Day(n), Day(n).parts(), Day(n + 1).parts());
            assert_eq!((Day::new(p.year, p.month, p.day), Day::parse(&d.iso())), (d, Some(d)));
            assert!(next.day == p.day + 1 || next.day == 1 && p.day == Day::length(p.month, p.year));
        }
    }

    #[test]
    fn 月底从最初的日期推算() {
        assert_eq!(days(&sub(Day::new(2027, 1, 31)), 6), ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30", "2027-05-31", "2027-06-30"]);
        assert_eq!(days(&paid_every(Cycle::QUARTERLY, Day::new(2026, 11, 30)), 3)[1..], ["2027-02-28", "2027-05-30"]);
    }

    #[test]
    fn 闰年() {
        assert_eq!(days(&paid_every(Cycle::YEARLY, Day::new(2028, 2, 29)), 5)[1..], ["2029-02-28", "2030-02-28", "2031-02-28", "2032-02-29"]);
        assert!(Day::length(2, 2100) == 28 && Day::length(2, 2000) == 29);
        for bad in ["2027-02-29", "2027-13-01", "乱写", ""] { assert_eq!(Day::parse(bad), None, "{bad}"); }
    }

    #[test]
    fn 下一期永远不早于今天() {
        let own = [Cycle::new(2, Unit::Week), Cycle::new(5, Unit::Month), Cycle::new(3, Unit::Year), Cycle::WEEKLY];
        for cycle in Cycle::PRESETS.into_iter().chain(own) {
            let s = paid_every(cycle, Day::new(2024, 1, 31));
            for n in 0..4000 {
                let today = Day::new(2024, 1, 31) + n;
                let next = s.next(today);
                assert!(next.day >= today && (next.index == 0 || s.charge(next.index - 1).day < today));
            }
        }
    }

    #[test]
    fn 夏令时前后都是上午九点() {
        for d in ["2027-03-13", "2027-03-14", "2027-03-15", "2027-11-06", "2027-11-07", "2027-11-08"].map(day) {
            let nine = d.at(540, &NEW_YORK);
            assert!(minute(nine, &NEW_YORK) == 540 && Day::of(nine, &NEW_YORK) == d);
        }
        // 拨快那天没有两点半，往后顺延，不能提前
        assert_eq!(minute(day("2027-03-14").at(150, &NEW_YORK), &NEW_YORK), 210);
        assert_eq!(minute(day("2027-03-28").at(90, &LONDON), &LONDON), 150);
    }
}

mod 状态 {
    use super::*;

    #[test]
    fn 到提醒日才标红() {
        let s = sub(dec(27));
        assert_eq!([dec(23), TODAY, dec(27), dec(28)].map(|d| s.status(d).is_due()), [false, true, true, false]);
    }

    #[test]
    fn 知道了只影响这一期() {
        let s = Subscription { handled: Some(dec(25)), ..sub(dec(25)) };
        assert_eq!(s.status(TODAY), Status::Handled(s.charge(0)));
        assert_eq!(s.status(dec(26)), Status::Waiting(s.charge(1)));
        assert!(s.status(Day::new(2027, 1, 22)).is_due());
    }

    #[test]
    fn 这期已付_直接看下一期() {
        let mut s = sub(dec(29));
        let (this, next) = (s.charge(0), s.charge(1));
        assert_eq!(s.payable(TODAY, None), Some(this));
        s.pay(this);
        assert_eq!((s.status(TODAY), s.coming(TODAY), s.payable(TODAY, None)), (Status::Paid(this, next), next, None));
        assert!(!s.status(dec(28)).is_due() && !s.status(dec(29)).is_due());
        // 过了这一天就和平常一样，一月照常提醒
        assert!(s.status(dec(30)) == Status::Waiting(next) && s.status(Day::new(2027, 1, 26)).is_due());
        let all = [s];
        assert_eq!((upcoming_total(&all, TODAY, 30), upcoming_total(&all, dec(31), 30), yearly_total(&all)), (vec![], vec![usd(10)], vec![usd(120)]));
        assert!(PLAN.due(&all, at(dec(28), 10, 0)).is_empty() && PLAN.upcoming(&all, at(TODAY, 8, 0), 400, 60)[0].0 == at(Day::new(2027, 1, 26), 9, 0));
    }

    #[test]
    fn 扣款失败后才付的_标的是过去那一期() {
        let mut s = sub(dec(20));
        assert_eq!((s.status(TODAY), s.payable(TODAY, None)), (Status::Passed(s.charge(0), s.charge(1)), Some(s.charge(0))));
        s.pay(s.charge(0));
        assert_eq!((s.status(TODAY), s.coming(TODAY)), (Status::Waiting(s.charge(1)), s.charge(1)));
    }

    #[test]
    fn 标错了能撤销() {
        // 过了扣款日才付的，那一期七天内都能撤销；约好的“稍后”还在
        let mut s = Subscription { snooze: Some(Snooze { due: Day::new(2027, 1, 20), until: at(Day::new(2027, 1, 18), 20, 0) }), ..sub(dec(20)) };
        s.pay(s.charge(0));
        assert_eq!([TODAY, dec(27), dec(28)].map(|d| s.settled(d)), [Some(s.charge(0)), Some(s.charge(0)), None]);
        s.pay(s.charge(1));
        let late = at(Day::new(2027, 1, 19), 10, 0);
        assert!(s.settled(Day::new(2027, 1, 19)) == Some(s.charge(1)) && PLAN.due(std::slice::from_ref(&s), late).is_empty());
        s.paid = None;
        assert_eq!(PLAN.due(&[s], late).len(), 1);
        // 周付的刚补付完上一期，先不问下一期，等到了提醒的日子再问
        let mut w = Subscription { leads: vec![1], ..paid_every(Cycle::WEEKLY, dec(20)) };
        w.pay(w.charge(0));
        assert_eq!((w.payable(TODAY, None), w.settled(TODAY), w.payable(dec(26), None)), (None, Some(w.charge(0)), Some(w.charge(1))));
        // 没设提醒的，等到扣款当天
        w.leads.clear();
        assert_eq!((w.payable(dec(26), None), w.payable(dec(27), None)), (None, Some(w.charge(1))));
    }

    #[test]
    fn 离扣款还远的不给标_免得标错一期() {
        // 刚扣过，下一期还有一个月：人说的“付过了”是刚过去的那一期
        let ok = |cycle, d| paid_every(cycle, d).payable(TODAY, None).is_some();
        let jan = |n| Day::new(2027, 1, n);
        assert!(!ok(Cycle::MONTHLY, jan(23)) && ok(Cycle::MONTHLY, jan(7)) && ok(Cycle::YEARLY, jan(23)) && !ok(Cycle::YEARLY, jan(24)) && !ok(Cycle::WEEKLY, dec(30)) && ok(Cycle::WEEKLY, dec(27)));
        // 提醒上写明是哪一期的，不看远近，但只认那一期
        let far = sub(jan(23));
        assert_eq!((far.payable(TODAY, Some(jan(23))), far.payable(TODAY, Some(dec(23)))), (Some(far.charge(0)), None));
        // 试用还没开始付钱，退订了的不用付
        let (trial, gone) = (Subscription { trial: true, ..sub(dec(26)) }, Subscription { ended: Some(TODAY), ..sub(dec(26)) });
        assert_eq!((trial.payable(TODAY, None), gone.payable(TODAY, None)), (None, None));
    }

    #[test]
    fn 付过之后改周期_看到的下次日期不变() {
        let mut s = sub(dec(31));
        s.pay(s.charge(0));
        s.set_cycle(Cycle::QUARTERLY, TODAY, at(TODAY, 9, 0));
        assert_eq!((s.paid, days(&s, 2)), (None, vec!["2027-01-31".into(), "2027-04-30".into()]));
        let mut t = sub(dec(29));
        t.pay(t.charge(0));
        t.set_date(Day::new(2027, 1, 30), at(TODAY, 9, 0));
        assert_eq!((t.paid, t.coming(TODAY).day), (None, Day::new(2027, 1, 30)));
        // 退订又恢复，付过的还是付过的
        let mut r = sub(dec(29));
        r.pay(r.charge(0));
        r.ended = Some(TODAY);
        r.revive(at(TODAY, 10, 0));
        assert_eq!(r.status(TODAY), Status::Paid(r.charge(0), r.charge(1)));
    }

    #[test]
    fn 过期未处理保留七天() {
        let s = sub(dec(25));
        let passed = Status::Passed(s.charge(0), s.charge(1));
        assert_eq!([dec(26), Day::new(2027, 1, 1), Day::new(2027, 1, 2)].map(|d| s.status(d)), [passed, passed, Status::Waiting(s.charge(1))]);
        assert_eq!(PASSED_DAYS, 7);
    }

    #[test]
    fn 从来不提醒的不标红也不算过期() {
        let s = with(dec(25), &[]);
        assert_eq!((s.status(dec(25)), s.status(dec(26))), (Status::Waiting(s.charge(0)), Status::Waiting(s.charge(1))));
    }

    #[test]
    fn 试用到期就是首次扣款日() {
        let s = Subscription { trial: true, ..sub(dec(26)) };
        assert!(s.status(TODAY).charge().unwrap().trial_end);
        assert_eq!(s.next(dec(27)), Charge { index: 1, day: Day::new(2027, 1, 26), trial_end: false });
    }

    #[test]
    fn 退订后停止提醒和统计_重新启用顺延() {
        let mut s = Subscription { ended: Some(Day::new(2026, 11, 2)), ..sub(Day::new(2026, 1, 31)) };
        assert_eq!(s.status(TODAY), Status::Ended(Day::new(2026, 11, 2)));
        assert!(upcoming_total(std::slice::from_ref(&s), TODAY, 30).is_empty());
        s.revive(at(TODAY, 12, 0));
        assert_eq!(s.status(TODAY).charge().unwrap().day, dec(31));
    }

    #[test]
    fn 改周期时下次扣款日不变_也不丢掉三十一号() {
        let (mut s, feb) = (sub(Day::new(2027, 1, 31)), Day::new(2027, 2, 10));
        s.set_cycle(Cycle::QUARTERLY, feb, at(feb, 9, 0));
        assert_eq!(days(&s, 4), ["2027-02-28", "2027-05-31", "2027-08-31", "2027-11-30"]);
        s.set_date(Day::new(2027, 3, 15), at(feb, 9, 0));
        assert_eq!(s.charge(1).day, Day::new(2027, 6, 15));
    }

    #[test]
    fn 周付改月付_从下一次扣款日算起() {
        let mut s = paid_every(Cycle::WEEKLY, Day::new(2027, 1, 1));
        s.set_cycle(Cycle::MONTHLY, Day::new(2027, 1, 5), at(Day::new(2027, 1, 5), 9, 0));
        assert_eq!(days(&s, 3), ["2027-01-08", "2027-02-08", "2027-03-08"]);
        // 误点成周付又点回来，31 号不能丢
        let (mut end, feb) = (sub(Day::new(2027, 1, 31)), Day::new(2027, 2, 10));
        for c in [Cycle::QUARTERLY, Cycle::WEEKLY, Cycle::MONTHLY] { end.set_cycle(c, feb, at(feb, 9, 0)); }
        assert_eq!(days(&end, 2), ["2027-02-28", "2027-03-31"]);
    }

    #[test]
    fn 试用结束后变成普通订阅() {
        let mut s = Subscription { trial: true, ..paid_every(Cycle::YEARLY, dec(20)) };
        let mut tidy = |d| s.graduate(d, &[3, 1], vec![14, 3, 1]);
        assert_eq!([dec(20), TODAY, dec(28), dec(29)].map(&mut tidy), [false, false, true, false], "没到期，和刚过期的 7 天里都不动");
        assert!(!s.trial && s.leads == [14, 3, 1] && s.next(TODAY).day == Day::new(2027, 12, 20));
        assert_eq!(s.anchor, dec(20), "起点不动：时钟一时走错又拨回来，原来的日子还在");
        // 自己改过提醒天数的，不动它
        let mut own = Subscription { trial: true, leads: vec![7], ..paid_every(Cycle::YEARLY, dec(20)) };
        assert!(own.graduate(dec(28), &[3, 1], vec![14, 3, 1]) && own.leads == [7]);
    }

    #[test]
    fn 改日期清掉确认_改金额不清() {
        let mut s = Subscription { handled: Some(dec(25)), ..sub(dec(25)) };
        (s.amount, s.leads) = (99.into(), vec![7, 1]);
        assert!(s.handled.is_some());
        s.set_date(dec(26), at(TODAY, 12, 0));
        assert!(s.handled.is_none() && s.status(TODAY).is_due());
    }

    #[test]
    fn 已过期的试用改周期后变成普通订阅() {
        let mut s = Subscription { trial: true, ..sub(Day::new(2026, 11, 30)) };
        s.set_cycle(Cycle::YEARLY, TODAY, at(TODAY, 9, 0));
        assert!(!s.trial && s.next(TODAY).day == dec(30));
    }

    #[test]
    fn 提前天数必须小于间隔() {
        let weekly = paid_every(Cycle::WEEKLY, TODAY);
        assert!(weekly.allows(3) && !weekly.allows(7) && !sub(TODAY).allows(28));
        let mut settings = Settings::default();
        settings.leads.insert("month".into(), vec![30, 7, 3, -1, i64::MIN]);
        let leads = |c, trial| settings.default_leads(c, trial);
        assert_eq!([leads(Cycle::MONTHLY, false), leads(Cycle::WEEKLY, false), leads(Cycle::new(5, Unit::Month), false), leads(Cycle::new(2, Unit::Week), false)], [vec![7, 3], vec![1], vec![7, 1], vec![3, 1]]);
        assert_eq!([leads(Cycle::YEARLY, false), leads(Cycle::YEARLY, true)], [vec![14, 3, 1], vec![3, 1]]);
    }
}

mod 提醒 {
    use super::*;

    #[test]
    fn 按提前天数在九点提醒() {
        let dates: Vec<_> = PLAN.upcoming(&[sub(dec(27))], at(dec(23), 12, 0), 5, 60).into_iter().map(|g| g.0).collect();
        assert_eq!(dates, [at(TODAY, 9, 0), at(dec(26), 9, 0)]);
    }

    #[test]
    fn 同一时刻合并_每个订阅一条() {
        let all = [sub(dec(27)), sub(dec(25)), sub(Day::new(2027, 1, 20))];
        let due: Vec<_> = PLAN.due(&all, at(TODAY, 9, 0)).into_iter().map(|r| r.subscription).collect();
        assert_eq!(due, [all[1].id, all[0].id]);
        assert_eq!(PLAN.upcoming(&all, at(TODAY, 8, 0), 400, 60)[0].1.len(), 2);
    }

    #[test]
    fn 离开几天后只补一条_过了扣款日的不补() {
        let all = [sub(dec(22)), sub(dec(25))];
        let due = PLAN.due(&all, at(TODAY, 20, 0));
        assert!(due.len() == 1 && due[0].subscription == all[1].id && due[0].date == at(TODAY, 9, 0));
    }

    #[test]
    fn 点过知道了就安静_下一期照常() {
        let all = [Subscription { handled: Some(dec(25)), ..sub(dec(25)) }];
        assert!(PLAN.due(&all, at(TODAY, 10, 0)).is_empty());
        assert_eq!(PLAN.upcoming(&all, at(TODAY, 8, 0), 400, 60)[0].0, at(Day::new(2027, 1, 22), 9, 0));
    }

    #[test]
    fn 新加的已经错过提醒时间就不补弹() {
        let s = Subscription { since: Some(at(TODAY, 15, 0)), ..sub(dec(25)) };
        assert!(s.status(TODAY).is_due() && PLAN.due(&[s], at(TODAY, 15, 1)).is_empty());
    }

    #[test]
    fn 稍后期间不重复打扰_到点只发一条() {
        let until = |h, m| Subscription { snooze: Some(Snooze { due: dec(25), until: at(TODAY, h, m) }), ..sub(dec(25)) };
        let mut s = until(10, 30);
        assert!(PLAN.due(std::slice::from_ref(&s), at(TODAY, 9, 30)).is_empty());
        let due = PLAN.due(std::slice::from_ref(&s), at(TODAY, 10, 30));
        assert_eq!(due.len(), 1);
        PLAN.tell(&mut s, &due[0], at(TODAY, 10, 30), None);
        assert!(s.snooze.is_none() && PLAN.due(&[s], at(TODAY, 10, 31)).is_empty());
        let nine = [until(9, 0)];
        assert!(PLAN.upcoming(&nine, at(TODAY, 8, 0), 400, 60)[0].1.len() == 1 && PLAN.due(&nine, at(TODAY, 9, 0)).len() == 1);
    }

    #[test]
    fn 送到以后不重复_换时区改时钟也一样() {
        let mut all = [sub(dec(25)), sub(dec(25))];
        let first = PLAN.due(&all, at(TODAY, 9, 0));
        assert_eq!(first.len(), 2);
        let mine = first.iter().find(|r| r.subscription == all[0].id).unwrap();
        PLAN.tell(&mut all[0], mine, at(TODAY, 9, 0), None);
        // 只送到一条，另一条还在
        let left = PLAN.due(&all, at(TODAY, 9, 1));
        assert!(left.len() == 1 && left[0].subscription == all[1].id);
        // 从上海飞到纽约，当地又到了同一天的九点
        assert!(Plan { zone: &NEW_YORK, ..PLAN }.due(&all[..1], TODAY.at(540, &NEW_YORK)).is_empty());
        // 时钟错拨到下个月弹过一次，拨回来以后，这个月的照常提醒
        all[0].told = Some(Told { due: Day::new(2027, 1, 25), on: Day::new(2027, 1, 24) });
        assert_eq!(PLAN.due(&all[..1], at(TODAY, 9, 0)).len(), 1);
        // 三天前提醒过，前一天还要再提醒
        all[0].told = Some(Told { due: dec(25), on: dec(22) });
        assert_eq!([(8, 59), (9, 0)].map(|(h, m)| PLAN.due(&all[..1], at(TODAY, h, m)).len()), [0, 1]);
    }

    #[test]
    fn 等送到的工夫改了设置或日期_也不会记错() {
        let mut s = sub(dec(25));
        let r = PLAN.due(std::slice::from_ref(&s), at(TODAY, 9, 0))[0];
        // 正弹着，提醒时间改成了十点；或者从上海飞到了纽约
        for later in [Plan { remind_at: 600, ..PLAN }, Plan { zone: &NEW_YORK, ..PLAN }] {
            let mut one = s.clone();
            later.tell(&mut one, &r, at(TODAY, 9, 0), None);
            assert_eq!(one.told, Some(Told { due: dec(25), on: TODAY }));
            assert!(later.due(&[one], TODAY.at(23 * 60, &NEW_YORK)).is_empty());
        }
        // 扣款日改到了后天，新日期的提醒已经看过；旧的那条才送到，不能把它冲掉
        (s.anchor, s.told) = (dec(26), Some(Told { due: dec(26), on: dec(23) }));
        let before = s.clone();
        PLAN.tell(&mut s, &r, at(TODAY, 9, 0), None);
        assert_eq!(s, before);
    }

    #[test]
    fn 补弹过的_当天不再弹第二条() {
        // 三天前那条没弹成，前一天早上八点半才补上；九点那条就不用了。只在面板里看到的，九点照常弹
        let s = sub(dec(25));
        let r = PLAN.due(std::slice::from_ref(&s), at(TODAY, 8, 30))[0];
        assert_eq!(r.date, at(dec(22), 9, 0));
        // 昨晚零点前弹的，过了零点才有回音，今天的不能算说过了
        for (popped, now, count) in [(Some(TODAY), (8, 30), 0), (None, (8, 30), 1), (Some(dec(23)), (0, 0), 1)] {
            let mut one = s.clone();
            PLAN.tell(&mut one, &r, at(TODAY, now.0, now.1), popped);
            assert_eq!(PLAN.due(&[one], at(TODAY, 9, 0)).len(), count);
        }
    }

    #[test]
    fn 系统替我们弹过的不再弹_新的提醒日照常() {
        let all = [sub(dec(25)), sub(dec(25))];
        let due = PLAN.due(&all, at(TODAY, 14, 0));
        let covered = |d, charge| PLAN.covered(&due, &[Shown { id: all[0].id, due: charge, at: at(d, 9, 1) }]);
        assert!(covered(TODAY, dec(25)).len() == 1 && covered(TODAY, dec(25))[0].subscription == all[0].id);
        // 三天前弹过的那条还留在通知中心里，今天这条要照常弹；别的期数也不算
        assert!(covered(dec(22), dec(25)).is_empty() && covered(TODAY, Day::new(2027, 1, 25)).is_empty());
    }

    #[test]
    fn 一年后才扣款的也排得进来() {
        let s = Subscription { leads: vec![14, 3, 1], ..paid_every(Cycle::YEARLY, TODAY + 380) };
        assert_eq!(PLAN.upcoming(&[s], at(TODAY, 9, 0), 400, 60)[0].0, at(TODAY + 366, 9, 0));
    }

    #[test]
    fn 稍后只给来得及的选项() {
        let later = |n, h, m| PLAN.later(Charge { index: 0, day: TODAY + n, trial_end: false }, at(TODAY, h, m));
        assert_eq!(later(2, 11, 45), [(Later::TwoHours, at(TODAY, 13, 45)), (Later::Tomorrow, at(TODAY + 1, 9, 0))]);
        assert_eq!(later(1, 11, 45), [(Later::TwoHours, at(TODAY, 13, 45))]);
        // 晚上十点半的两小时后落在夜里，顺延到早上；明天就扣款的来不及，不显示
        assert_eq!(later(2, 22, 30), [(Later::TwoHours, at(TODAY + 1, 8, 30)), (Later::Tomorrow, at(TODAY + 1, 9, 0))]);
        assert!(later(1, 22, 30).is_empty() && later(0, 11, 0).len() == 1 && later(0, 22, 30).is_empty());
    }

    #[test]
    fn 夜间顺延到早上八点半() {
        let after = |h, m| after_quiet(at(TODAY, h, m), &SHANGHAI);
        assert_eq!([after(23, 0), after(0, 30), after(8, 30), after(22, 59)], [at(TODAY + 1, 8, 30), at(TODAY, 8, 30), at(TODAY, 8, 30), at(TODAY, 22, 59)]);
    }

    /// 只求最早一条的，和列出一年多再取第一条的，答案一样
    #[test]
    fn 下一次提醒_两种算法一样() {
        let mut seed = 20_261_224u64;
        let mut roll = |n: i64| { seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); (seed >> 33) as i64 % n };
        for _ in 0..20_000 {
            let now = at(TODAY, roll(24), roll(60));
            let all: Vec<_> = (0..1 + roll(4))
                .map(|_| {
                    let unit = [Unit::Week, Unit::Month, Unit::Year][roll(3) as usize];
                    let mut s = paid_every(Cycle::new(1 + roll(if unit == Unit::Year { 1 } else { 5 }), unit), TODAY + roll(60) - 30);
                    s.leads = [14, 7, 3, 1, 0].into_iter().filter(|_| roll(3) == 0).collect();
                    let due = s.next(TODAY).day;
                    match roll(5) { 0 => s.handled = Some(due), 1 => s.paid = Some(due), 2 => s.told = Some(Told { due, on: due - roll(8) }), 3 => s.snooze = Some(Snooze { due, until: now + roll(200_000) - 50_000 }), _ => {} }
                    s
                })
                .collect();
            assert_eq!(PLAN.next(&all, now, |s| s.leads.clone()), PLAN.upcoming(&all, now, 1_200, 1).first().map(|g| g.0), "{all:?} {now}");
        }
    }

    #[test]
    fn 下一次提醒_几年以后的也找得到() {
        let s = Subscription { paid: Some(dec(25)), ..paid_every(Cycle::new(2, Unit::Year), dec(25)) };
        assert_eq!(PLAN.next(&[s], at(TODAY, 12, 0), |s| s.leads.clone()), Some(at(Day::new(2028, 12, 22), 9, 0)));
        assert_eq!(PLAN.next(&[with(dec(25), &[])], at(TODAY, 12, 0), |s| s.leads.clone()), None);
        // 不提前提醒，但“稍后”说的是再往后的一期
        let s = Subscription { snooze: Some(Snooze { due: Day::new(2027, 1, 8), until: at(Day::new(2027, 1, 7), 10, 0) }), ..Subscription { leads: vec![], ..paid_every(Cycle::new(1, Unit::Week), dec(18)) } };
        assert_eq!(PLAN.next(&[s], at(TODAY, 12, 0), |s| s.leads.clone()), Some(at(Day::new(2027, 1, 7), 10, 0)));
    }

    #[test]
    fn 下一次提醒_试用转正后按正常的天数() {
        let s = Subscription { trial: true, told: Some(Told { due: dec(25), on: TODAY }), ..paid_every(Cycle::new(1, Unit::Year), dec(25)) };
        assert_eq!(PLAN.next(&[s], at(TODAY, 12, 0), |_| vec![14, 3, 1]), Some(at(Day::new(2027, 12, 11), 9, 0)));
    }

    #[test]
    fn 提醒时间设在夜里时_挪到同一天里不打扰的时候() {
        let first = |remind_at, quiet, s, now| Plan { remind_at, quiet, ..PLAN }.upcoming(&[s], now, 400, 60)[0].0;
        assert_eq!(first(7 * 60, true, with(dec(25), &[1]), at(dec(23), 12, 0)), at(TODAY, 8, 30));
        assert_eq!(first(7 * 60, false, with(dec(25), &[1]), at(dec(23), 12, 0)), at(TODAY, 7, 0));
        // 晚上十一点半的提前一点，不能拖到第二天，那时可能已经扣完了
        assert_eq!(first(23 * 60 + 30, true, with(TODAY, &[0]), at(TODAY, 9, 0)), at(TODAY, 22, 59));
    }

    #[test]
    fn 换时区后仍在当地九点() {
        for zone in [TOKYO, NEW_YORK, SHANGHAI] {
            let next = Plan { zone: &zone, ..PLAN }.upcoming(&[with(dec(25), &[1])], dec(23).at(0, &zone), 400, 60)[0].0;
            assert_eq!((minute(next, &zone), Day::of(next, &zone)), (540, TODAY));
        }
    }

    #[test]
    fn 一次最多安排六十条() {
        let many: Vec<_> = (0..40).map(|n| Subscription { leads: vec![1, 3, 5], ..paid_every(Cycle::WEEKLY, TODAY + n % 7) }).collect();
        assert_eq!(PLAN.upcoming(&many, at(TODAY, 0, 0), 200, 60).len(), 60);
    }
}

mod 金额 {
    use super::*;

    #[test]
    fn 写法() {
        for (amount, code, want, plain) in [
            ("1234.5", "USD", "$1,234.50", "1234.50"), ("1200", "JPY", "JP¥1,200", "1200"), ("79.99", "TRY", "₺79.99", "79.99"), ("1299000", "CNY", "¥1,299,000.00", "1299000.00"), ("5", "HKD", "HK$5.00", "5.00"),
            ("12", "CHF", "CHF 12.00", "12.00"), ("0", "USD", "$0.00", ""),
        ] {
            let a = Amount::read(amount).unwrap();
            assert_eq!((money::text(a, code).as_str(), money::plain_text(a, code).as_str()), (want, plain));
        }
    }

    #[test]
    fn 手打的金额() {
        for (text, want) in [("1,299.00", "1299"), (" 20 ", "20"), ("２０．５", "20.5")] { assert_eq!(money::parse(text), Amount::read(want)); }
        for bad in ["", "0", "-3", "abc", "1.234", "1.2.3", ".", "12元"] { assert_eq!(money::parse(bad), None, "{bad}"); }
    }

    #[test]
    fn 小数不走样() {
        let a = Amount::read("20.99").unwrap();
        assert_eq!(add((0..100).map(|_| (a, "USD"))), [usd(2099)]);
        assert_eq!(a.plain(), "20.99");
    }

    #[test]
    fn 未来三十天逐笔计入_各币种分开() {
        let all = [priced("周付", "2", "USD", Cycle::WEEKLY, TODAY), priced("月付", "20", "USD", Cycle::MONTHLY, TODAY + 1), priced("里拉", "80", "TRY", Cycle::MONTHLY, TODAY + 29), priced("太远", "99", "EUR", Cycle::MONTHLY, TODAY + 30)];
        assert_eq!(upcoming_total(&all, TODAY, 30), [usd(30), ("TRY".into(), 80.into())]);
    }

    #[test]
    fn 点过知道了仍计入_试用的首次扣款也计入() {
        let all = [Subscription { handled: Some(TODAY + 1), ..priced("A", "20", "USD", Cycle::MONTHLY, TODAY + 1) }, Subscription { trial: true, ..priced("B", "5", "USD", Cycle::MONTHLY, TODAY + 2) }];
        assert_eq!(upcoming_total(&all, TODAY, 30), [usd(25)]);
    }

    #[test]
    fn 一年合计() {
        for (amount, cycle, want) in [("36.90", Cycle::QUARTERLY, "147.6"), ("1", Cycle::WEEKLY, "52"), ("100", Cycle::new(2, Unit::Year), "50")] { assert_eq!(priced("A", amount, "USD", cycle, TODAY).per_year(), Amount::read(want).unwrap()); }
    }
}

#[test]
fn 存下的时刻() {
    let t = Day::new(2026, 12, 27).at(13 * 60 + 5, &GMT) + 9;
    assert_eq!(mio_core::day::stamp(t), "2026-12-27T13:05:09Z");
    assert_eq!(["2026-12-27T13:05:09Z", "2026-12-27T13:05:09.25Z", "2026-12-27", "2026-12-27T25:00:00Z"].map(mio_core::day::read_stamp), [Some(t), Some(t), None, None]);
}
