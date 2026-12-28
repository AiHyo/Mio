//! 和 Mac 版的 BillTests.swift 对应，149 页模拟账单用的是同一份
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use mio_core::bills::{Area, Bill, Scan, Scrap};
use mio_core::day::Day;
use mio_core::money::Amount;
use mio_core::subscription::Cycle;
use serde_json::Value;

const TODAY: Day = Day(20811);
const NEXT: &str = "Next payment: January 5, 2027";

fn cycle(c: Option<Cycle>) -> Option<String> { c.map(|c| format!("{} {}", c.count, ["week", "month", "year"][c.unit as usize])) }
fn amount(s: &str) -> Amount { Amount::read(s).unwrap() }
fn day(y: i64, m: i64, d: i64) -> Option<Day> { Some(Day::new(y, m, d)) }
fn scrap(text: &str, x: f64, y: f64, w: f64, h: f64) -> Scrap { Scrap { text: text.into(), area: Area { x, y, w, h } } }

/// 一行一行往下排的页面。一行里用 | 隔开的是左右几格，# 开头的是大字
fn read_on(lines: &[&str], today: Day) -> Vec<Bill> {
    let mut all = vec![];
    for (n, line) in lines.iter().enumerate() {
        for (k, t) in line.split('|').filter(|t| !t.is_empty()).enumerate() {
            let (big, s) = (t.starts_with("# "), t.trim_matches(['#', ' ']));
            let (h, wide) = if big { (40., 20.) } else { (16., 8.) };
            all.push(scrap(s, 40. + k as f64 * 300., 40. + n as f64 * 30. - if big { 12. } else { 0. }, (s.chars().count() as f64 * wide).min(280.), h));
        }
    }
    Bill::read(&Scan { han: all.clone(), latin: all, close: vec![] }, today)
}
fn read(lines: &[&str]) -> Vec<Bill> { read_on(lines, TODAY) }
fn one(lines: &[&str]) -> Bill { read(lines).remove(0) }
fn listed(b: &Bill) -> Vec<Amount> { b.amounts.iter().map(|o| o.amount).collect() }

/// 一处都不能认错，四项都写着的页面里全填对的不能变少
#[test]
fn 模拟账单页() {
    let mut wrong = vec![];
    for (set, full) in [("mine", 18), ("a", 20), ("b", 19), ("c", 18), ("d", 18)] {
        let file = format!("{}/../../Tests/MioCoreTests/Bills/{set}.json", env!("CARGO_MANIFEST_DIR"));
        let pages: BTreeMap<String, Value> = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let mut right = 0;
        for (name, page) in &pages {
            let lines = |k: usize| page["scan"][k].as_array().unwrap().iter().map(|l| scrap(l[0].as_str().unwrap(), l[1].as_f64().unwrap(), l[2].as_f64().unwrap(), l[3].as_f64().unwrap(), l[4].as_f64().unwrap())).collect();
            let got = Bill::read(&Scan { han: lines(2), latin: lines(3), close: lines(4) }, TODAY);
            let want = &page["want"];
            let mut miss = |what: &str| wrong.push(format!("{set}/{name} {what}"));
            if let Some(rows) = want["几个"].as_array() {
                if got.len() != rows.len() { miss(&format!("有 {} 个，认出 {} 个", rows.len(), got.len())); }
                for (b, r) in got.iter().zip(rows) {
                    let price = amount(&r[1].as_str().map_or_else(|| r[1].to_string(), Into::into));
                    let text = |k: usize| r[k].as_str().unwrap();
                    let ok = b.amount.is_none_or(|a| a == price) && b.day.is_none_or(|d| d.iso() == text(4)) && b.days.iter().all(|d| d.iso() == text(4)) && cycle(b.cycle).is_none_or(|c| c == text(3))
                        && b.currency.is_none_or(|c| c == text(2)) && b.amounts.iter().all(|o| o.amount == price && o.currency.is_none_or(|c| c == text(2)) && cycle(o.cycle).is_none_or(|c| c == text(3)));
                    if !ok { miss(&format!("{r}")); }
                }
                continue;
            }
            if got.len() > 1 { miss("只有一个"); }
            let b = got.into_iter().next().unwrap_or_default();
            if want["停了"] == true {
                if !b.stopped || b.day.is_some() { miss("已经停了"); }
                continue;
            }
            if b.stopped { miss("没停"); }
            let (sure, fine) = (|k: &str| want[k].as_str().map(str::to_owned), |k: &str| want["也行"][k].as_str().map(str::to_owned));
            let number = |s: Option<String>| s.map(|s| amount(&s).plain());
            // 空着可以；填了就得对
            let mut check = |what: &str, got: Option<String>, want: Option<String>, fine: Option<String>| if got.is_some() && got != want.clone().or(fine) { miss(&format!("{what} {got:?} 该是 {want:?}")); };
            check("金额", b.amount.map(Amount::plain), number(sure("amount")), number(fine("amount")));
            check("日期", b.day.map(Day::iso), sure("day"), fine("day"));
            check("周期", cycle(b.cycle), sure("cycle"), fine("cycle"));
            for c in std::iter::once(b.currency).chain(b.amounts.iter().map(|o| o.currency)) { check("货币", c.map(Into::into), sure("currency"), fine("currency")); }
            for o in &b.amounts { check("选项的周期", cycle(o.cycle), sure("cycle"), fine("cycle")); }
            let mut days: Vec<String> = b.days.iter().map(|d| d.iso()).collect();
            let mut sums: Vec<String> = b.amounts.iter().map(|o| o.amount.plain()).collect();
            let choice = |k: &str| want["选"][k].as_array().map(|l| l.iter().map(|x| x.as_str().unwrap().to_owned()).collect::<Vec<_>>());
            if let Some(mut list) = choice("day") {
                (days.sort(), list.sort());
                if days != list { miss("该让人选日期"); }
            } else {
                for d in days { check("列出来的日期", Some(d), sure("day"), fine("day")); }
            }
            if let Some(list) = choice("amount") {
                let mut list: Vec<String> = list.iter().map(|a| amount(a).plain()).collect();
                (sums.sort(), list.sort());
                if sums != list { miss("该让人选金额"); }
            } else if let Some(right) = number(sure("amount")) {
                if sums.iter().any(|a| *a != right) { miss("列出来的金额"); }
            } else if let Some(right) = number(fine("amount")) {
                if !sums.is_empty() && !sums.contains(&right) { miss("列出来的金额里没有对的"); }
            }
            let trial = want["trial"] == true;
            if b.trial && !trial && want["也行"]["trial"] != true { miss("不是试用"); }
            let complete = ["amount", "currency", "cycle", "day"].iter().all(|k| want[*k].is_string());
            if complete && b.amount.is_some() && b.currency.is_some() && b.cycle.is_some() && b.day.is_some() && b.trial == trial { right += 1; }
        }
        if right < full { wrong.push(format!("{set} 四项全填对的只有 {right} 页，以前有 {full} 页")); }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// 页面上的字，和该认出来的卡，写成“网络 种类 末四位”
#[test]
fn 看得出是哪张卡() {
    let written = [
        ("Visa 4111 1111 1111 1234", "visa  1234"), ("Visa 4111 11** **** 1234", "visa  1234"), ("Visa 4111 **** ****", ""), ("Visa ••1234 2028", "visa  1234"), ("Visa ••••1234 08/29", "visa  1234"),
        ("VISA|•••• 1234", "visa  1234"), ("Discover •••• 1234", "discover  1234"), ("Karte endet auf 1234", "  1234"), ("Your account will be charged: Visa ending in 1234", "visa  1234"),
        ("招商银行信用卡(1234)", " credit 1234"), ("微信支付（招商银行 储蓄卡 尾号1234）", " debit 1234"), ("Visa credit card ••1234\nMastercard ••5678", "visa credit 1234, mastercard  5678"),
        ("Discover 2026 plans\nGift card 1000 points", ""), ("SEPA-Lastschrift|•••• 1234", ""), ("手机号 138****1234", ""), ("Visa expires 08/2029", ""), ("Amex 3782 822463 10005", ""), ("Phone ending in 1234", ""), ("Customer ID: **** 1234", ""),
        ("Visa credit card ••1234\nVisa debit card ••1234", "visa credit 1234, visa debit 1234"), ("Visa ••1234\nVisa ••1234", "visa  1234"), ("Mastercard Platinum ••1234", "mastercard  1234"), ("We accept Visa and Mastercard|•••• 1234", "  1234"),
        ("Visa Debit ••1234, Mastercard Credit ••5678", "visa debit 1234, mastercard credit 5678"), ("支付宝|尾号 1234", ""), ("招商银行(1234)", "  1234"), ("银行账户 尾号1234", ""), ("UnionPay 6222 0212 3456 7890", "unionpay  7890"),
    ];
    for (text, want) in written {
        let lines: Vec<&str> = ["Premium", "$20.00 / month"].into_iter().chain(text.split('\n')).collect();
        let got: Vec<String> = read(&lines).iter().flat_map(|b| &b.cards).map(|c| format!("{} {} {}", c.brand(), c.kind.map_or("", |k| k.key()), c.last4())).collect();
        assert_eq!(got.join(", "), want, "{text}");
    }
    // 两遍认出来的尾号不一样，不能拿同一行里的有效期凑数
    let cards = |a: &str, b: &str| -> Vec<String> {
        let at = |s: &str| vec![scrap("Premium $20.00 / month", 40., 40., 300., 16.), scrap(s, 40., 80., 300., 16.)];
        Bill::read(&Scan { han: at(a), latin: at(b), close: vec![] }, TODAY).iter().flat_map(|b| &b.cards).map(|c| c.last4().to_owned()).collect()
    };
    assert!(cards("Visa ending in 2023 exp 12/2028", "Visa ending in 2028 exp 12/2028").is_empty());
    assert_eq!(cards("Vlsa endlng 1n 2023", "Visa ending in 2023"), ["2023"], "另一遍把字拼错了，数字对得上就行");
    assert!(cards("信用卡 Visa •••• 2028 有效期 12/2028", "Visa •••• 2023 exp 12/2028").is_empty());
}

#[test]
fn 很长很怪的字也很快() {
    for piece in ["x", "• ", "card ", "visa •", "card number ", "4111 "] {
        let start = Instant::now();
        read(&[&format!("Visa {}12345", piece.repeat(400))]);
        assert!(start.elapsed() < Duration::from_secs(1), "{piece}");
    }
    let lines: Vec<String> = std::iter::once("Name | Next payment | Price".into()).chain((0..60).map(|n| format!("Service {n} | January {}, 2027 | ${}.00", n % 27 + 1, n + 1))).collect();
    let start = Instant::now();
    assert_eq!(read(&lines.iter().map(|l| &**l).collect::<Vec<_>>()).len(), 60);
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn 日子() {
    for lines in [&["Monthly plan $20", "Visa ending in 1234 • Expires January 31, 2029"][..], &["Premium", "$20.00 / month", "Payment method", "Visa •••• 4242", "Expires January 31, 2029"], &["会员套餐 ¥25/月", "银行卡 尾号 1234", "有效期至 2029-01-31"]] { assert_eq!(one(lines).day, None, "{lines:?}"); }
    assert_eq!(one(&["Premium-Abo 9,99 € pro Monat", "Nächste Lieferung: 10. Januar 2027", "Verlängerung: 5. Januar 2027"]).day, day(2027, 1, 5));
    let b = one(&["Current plan", "Basic $10/month", "", "", "", "Other plans", "Pro $20/month", "First payment on January 15, 2027"]);
    assert_eq!((b.day, b.amount), (None, Some(10.into())));
    // 分不清月和日的列出来
    let b = read_on(&["Trial starts: 03/02/2027", "Next payment: 03/09/2027", "$20.00 / month"], Day::new(2027, 3, 1)).remove(0);
    assert_eq!((b.day, b.days), (None, vec![Day::new(2027, 3, 9), Day::new(2027, 9, 3)]));
    assert_eq!(one(&["Last payment: 12/05/2026", "Next payment: 01/05/2027", "$20.00 / month"]).day, day(2027, 1, 5), "上次和下次是同一号");
    assert_eq!(one(&["Mon abonnement", "Prochain prélèvement | 03/02/2027", "Votre formule | 11,99 € / mois", "Facturation mensuelle"]).day, day(2027, 2, 3), "法语页面日在前");
    assert_ne!(one(&["$20.00 / mes", "$20.00 al mes", "Next payment: 03/08/2027", "Plan por mes"]).day, day(2027, 8, 3));
    let b = read_on(&["会员 ¥25/月", "每月31日扣款"], Day::new(2027, 2, 3)).remove(0);
    assert_eq!((b.day, b.month_day), (day(2027, 2, 28), Some(31)));
    assert_eq!(one(&["会员 ¥25/月", "每月15日扣款"]).month_day, None);
    for s in ["2027-01-05", "2027/1/5", "2027年1月5日", "Jan 5, 2027", "5 January 2027", "5. Januar 2027", "5 Ocak 2027", "5 de enero de 2027", "05.01.2027", "1月5日", "Jan 5", "12 天后", "in 12 days", "每月5日"] { assert_eq!(one(&["$20.00 / month", &format!("Next payment {s}")]).day, day(2027, 1, 5), "{s}"); }
}

#[test]
fn 金额和周期() {
    for s in ["$10/month billed annually", "$10 / month, billed yearly"] {
        let b = one(&[s, NEXT]);
        assert_eq!((b.amount, b.cycle), (None, Some(Cycle::YEARLY)), "折算的月价不当成要扣的钱：{s}");
    }
    let b = one(&["$8/month, billed annually at $96", "Renews January 5, 2027"]);
    assert_eq!((b.amount, b.cycle), (Some(96.into()), Some(Cycle::YEARLY)));
    for s in ["Next monthly payment: $10 on January 5, 2027", "Your next monthly charge of $10 is on January 5, 2027"] { assert_eq!(one(&["Annual plan", s]).cycle, Some(Cycle::MONTHLY), "{s}"); }
    for s in ["You used 5 GB this month", "Starts next year", "Rest of the quarter"] { assert_eq!(one(&["Total $20.00", s, NEXT]).cycle, None, "{s}"); }
    for s in ["Previous annual payment: $120", "Letzte jährliche Zahlung: 120 €"] { assert_eq!(one(&[s, "Next payment: $10/month on January 5, 2027"]).cycle, Some(Cycle::MONTHLY), "{s}"); }
    // 让人选的金额各带各的周期。含税和不含税的，差不了多少，周期是一回事
    let b = one(&["Price $10/month", "Price $100/year", "Price $150", NEXT]);
    assert_eq!(b.amounts.iter().map(|o| (o.amount, o.cycle)).collect::<Vec<_>>(), [(10.into(), Some(Cycle::MONTHLY)), (100.into(), Some(Cycle::YEARLY)), (150.into(), None)]);
    let b = one(&["Price $24.00/month", "Price $26.40", NEXT]);
    assert!(b.amounts.len() == 2 && b.cycle == Some(Cycle::MONTHLY) && b.amounts.iter().all(|o| o.cycle.is_none()));
    let b = one(&["# ¥1200", "The subscription price is €10.50 for your plan", NEXT]);
    assert_eq!((b.amount, b.amounts.iter().map(|o| (o.amount.plain(), o.currency)).collect::<Vec<_>>()), (None, vec![("1200".into(), None), ("10.5".into(), Some("EUR"))]));
    // 预估出来的、到今天为止累计的，只给参考
    let b = one(&["Month-to-date usage", "$14.63", "Estimated monthly total: $18.94", "Your next invoice will be issued on January 1, 2027"]);
    assert_eq!((b.amount, listed(&b), b.day), (None, vec![amount("18.94")], day(2027, 1, 1)));
    assert_eq!(one(&["预计扣款金额：¥25", "预计扣款日期：2027年1月5日"]).amount, Some(25.into()));
    assert_eq!(one(&["Unmetered bandwidth", "$10/month", NEXT]).amount, Some(10.into()));
    assert_eq!(one(&["Metered billing", "$10/month", NEXT]).amount, None);
    for (s, a, c) in [("$20.00/month", "20", "USD"), ("US$1,299.00", "1299", "USD"), ("1.299,00 €", "1299", "EUR"), ("₺249,90 / ay", "249.9", "TRY"), ("NT$390", "390", "TWD"), ("月額790円（税込）", "790", "JPY"), ("新臺幣199元", "199", "TWD")] {
        let b = one(&[&format!("Price {s}"), NEXT]);
        assert_eq!((b.amount, b.currency), (Some(amount(a)), Some(c)), "{s}");
    }
}

#[test]
fn 货币和名字() {
    let currency = |l: &[&str]| one(l).currency;
    assert_eq!(currency(&["次回請求額: ¥1,200", "次回請求日: 2027年1月15日"]), Some("JPY"));
    assert_eq!(currency(&["下次扣费日期: 2027年1月15日", "扣费金额: ¥25"]), Some("CNY"));
    assert_eq!(currency(&["月 ¥25", "2027年1月15日 自動"]), None);
    assert_eq!(currency(&[NEXT, "$20.00 + GST"]), None);
    assert_eq!(currency(&[NEXT, "$20.00"]), Some("USD"));
    let two = read(&["Name | Next payment | Price", "Tokyo VPS | January 5, 2027 | $10.00", "Osaka VPS | January 5, 2027 | $10.00"]);
    assert_eq!(two.iter().map(|b| &*b.name).collect::<Vec<_>>(), ["Tokyo VPS", "Osaka VPS"], "同一天扣同样钱的两个都在");
    let three = read(&["Name | Renews on | Price", "Netflix | January 5, 2027 | €10.00", "Spotify | January 5, 2027 | $10.00", "Notion | January 9, 2027 | $10.00"]);
    assert_eq!(three.iter().map(|b| b.brand).collect::<Vec<_>>(), [Some("netflix"), Some("spotify"), Some("notion")]);
}

/// 细笔画挤在一起，billed annually 常被认丢几个字母；大字价格后面小小的“/ 月”，常被认成“1月”
#[test]
fn 认丢了字也看得懂() {
    for s in ["$8/month, bled annuall at $96", "$8 month, billed anally at $96", "$8/montn biled anualy at $96", "$8/month, bitled annuallyar $96", "$8/month, bil1ed annua1ly at $96"] {
        let b = one(&[s, "Renews on Mar 3, 2027"]);
        assert_eq!((b.amount, b.cycle), (Some(96.into()), Some(Cycle::YEARLY)), "{s}");
    }
    assert_eq!(one(&["Cloud-based analytics", "Next payment: $20 on January 5, 2027"]).cycle, None);
    // 中文那遍数字认错了，放大再看的那一眼和另一遍对得上，就听它们的
    let at = |t: &str, y: f64| scrap(t, 40., y, 260., 20.);
    let next = || at("Renews on Mar 3, 2027", 90.);
    let b = Bill::read(&Scan { han: vec![at("$8/month, bXd anX $g6", 40.), next()], latin: vec![at("$8 month, bXd anX at $96", 40.), next()], close: vec![at("$8/month, billed annually at $96", 40.)] }, TODAY).remove(0);
    assert_eq!((b.amount, b.cycle), (Some(96.into()), Some(Cycle::YEARLY)));
    let lines = vec![scrap("NT$149", 40., 40., 110., 40.), scrap("1月", 156., 60., 28., 16.), scrap("下次扣款日 2027年1月5日", 40., 110., 200., 16.), scrap("想與家人一起聽？", 40., 200., 140., 18.), scrap("NT$249 / 月", 40., 230., 90., 16.)];
    let b = Bill::read(&Scan { han: lines.clone(), latin: lines, close: vec![] }, TODAY).remove(0);
    assert_eq!((b.amount, b.cycle, b.day), (Some(149.into()), Some(Cycle::MONTHLY), day(2027, 1, 5)));
}
