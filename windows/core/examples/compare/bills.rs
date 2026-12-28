//! 认账单的题：拿模拟账单页随意删改、拼接，两边各认一遍
use std::sync::LazyLock;

use mio_core::bills::{Area, Bill, Scan, Scrap};
use mio_core::day::Day;
use mio_core::money::Amount;
use mio_core::subscription::Cycle;

use super::Dice;

/// 每一页的三遍：中文那遍、拉丁那遍、放大再看的
static PAGES: LazyLock<Vec<[Vec<Scrap>; 3]>> = LazyLock::new(|| {
    let mut out = vec![];
    for set in ["mine", "a", "b", "c", "d"] {
        let file = format!("{}/../../Tests/MioCoreTests/Bills/{set}.json", env!("CARGO_MANIFEST_DIR"));
        let all: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        for page in all.as_object().unwrap().values() {
            let lines = |k: usize| page["scan"][k].as_array().unwrap().iter().map(|l| Scrap { text: l[0].as_str().unwrap().replace(['\t', '\n', '\x1e', '\x1f'], " "), area: Area { x: l[1].as_f64().unwrap(), y: l[2].as_f64().unwrap(), w: l[3].as_f64().unwrap(), h: l[4].as_f64().unwrap() } }).collect();
            out.push([lines(2), lines(3), lines(4)]);
        }
    }
    out
});
static TEXTS: LazyLock<Vec<&'static str>> = LazyLock::new(|| PAGES.iter().flat_map(|p| p[..2].iter().flatten().map(|s| &*s.text)).collect());

const PARTS: &[&str] = &[
    "Next payment", "下次扣款", "次回請求日", "Renews on", "自动续费", "January 5, 2027", "2027-01-19", "05/01/2027", "1/8/2027", "2月31日", "每月31日", "$9.99", "¥25", "€120", "9,99 €", "₺249,90", "NT$390", "1.299,00 €", "20 USD", "¥1,200", "/ month", "/月", "per year", "billed annually",
    "按年付", "年付", "包年包月", "every 3 months", "Total", "合计", "税", "+ tax", "Visa •••• 1234", "尾号 5678", "ending in 2028", "Cancelled", "已取消自动续费", "free trial", "试用到期", "Last payment", "上次扣款", "Estimated", "Other plans", "其他套餐", "升级到", "Netflix", "GitHub Copilot", "Claude Pro",
    "【喜马拉雅】", "Your receipt for Bear Pro", "https://github.com/settings/billing", "in 12 days", "12 天后", "-", "|", ",", "。", ":", "(", ")", "~", "一", "0", "1", "三个月", "first month", "首月", "kr", "ft", "块", "元",
];

pub fn case(d: &mut Dice) -> String {
    let mut page = PAGES[d.to(PAGES.len() as i64) as usize].clone();
    let rough = d.to(5);
    if rough == 4 {
        // 从头编一页：几行几列，每格一句
        let (rows, columns) = (2 + d.to(8), 1 + d.to(3));
        page = [vec![], vec![], vec![]];
        for k in 0..rows * columns {
            let text = if d.one_in(3) { d.pick(&TEXTS).to_owned() } else { d.say(PARTS, 4, &[" ", " ", ""]) };
            let h = d.pick(&[16., 16., 16., 18., 14., 40.]);
            let area = Area { x: 40. + (k % columns) as f64 * 300., y: 40. + (k / columns) as f64 * d.pick(&[24., 30., 30., 46.]) - h / 2., w: (text.chars().count() as f64 * h / 2.).min(280.), h };
            for side in 0..2 { if !d.one_in(8) { page[side].push(Scrap { text: text.clone(), area }); } }
        }
    }
    for side in 0..3 {
        for _ in 0..rough * 3 {
            let n = page[side].len() as i64;
            if n == 0 { break; }
            let k = d.to(n) as usize;
            match d.to(8) {
                0 => drop(page[side].remove(k)),
                1 => page[side][k].text = d.pick(&TEXTS).into(),
                2 => page[side][k].text = d.say(PARTS, 4, &[" ", " ", ""]),
                3 => page[side][k].text += &d.say(PARTS, 2, &[" ", ""]),
                4 => page[side][k].area.y += d.to(60) as f64 - 30.,
                5 => page[side][k].area.h *= d.pick(&[0.7, 1.3, 2.]),
                6 => {
                    let mut t: Vec<char> = page[side][k].text.chars().collect();
                    let at = d.to(t.len().max(1) as i64) as usize;
                    if at < t.len() { if d.one_in(2) { t[at] = d.pick(&['0', '1', '7', '8', ' ', '.', ',', 'l', '月', '\u{301}', 'I', '-']); } else { t.remove(at); } }
                    page[side][k].text = t.into_iter().collect();
                }
                _ => {
                    // 认的那遍改了，另一遍也常常跟着改
                    let one = page[side][k].clone();
                    if side < 2 { if let Some(o) = page[1 - side].iter_mut().find(|o| (o.area.x - one.area.x).abs() < 20. && (o.area.y - one.area.y).abs() < 10.) { o.text = one.text; } }
                }
            }
        }
    }
    let list = |s: &Vec<Scrap>| s.iter().map(|s| format!("{}\x1f{}\x1f{}\x1f{}\x1f{}", s.text, s.area.x, s.area.y, s.area.w, s.area.h)).collect::<Vec<_>>().join("\x1e");
    format!("A\t{}\t{}\t{}\t{}", (Day::new(2026, 12, 24) + if d.one_in(2) { 0 } else { d.to(120) - 60 }).iso(), list(&page[0]), list(&page[1]), list(&page[2]))
}

pub fn answer(f: &[&str]) -> String {
    let list = |s: &str| -> Vec<Scrap> {
        s.split('\x1e').filter(|l| !l.is_empty()).map(|l| {
            let p: Vec<&str> = l.split('\x1f').collect();
            let n = |k: usize| p[k].parse().unwrap();
            Scrap { text: p[0].into(), area: Area { x: n(1), y: n(2), w: n(3), h: n(4) } }
        }).collect()
    };
    let scan = Scan { han: list(f[2]), latin: list(f[3]), close: list(f[4]) };
    let cycle = |c: Option<Cycle>| c.map_or(String::new(), |c| format!("{} {}", c.count, ["week", "month", "year"][c.unit as usize]));
    let offer = |a: Amount, currency: Option<&str>, c: Option<Cycle>| format!("{} {} {}", a.plain(), currency.unwrap_or("?"), cycle(c));
    let one = |b: &Bill| {
        format!(
            "{}/{}/{}/{}/{}/{} {}/{} {}/{}/{}/{}",
            b.name,
            b.brand.unwrap_or("?"),
            b.amount.map_or("?".into(), Amount::plain),
            b.currency.unwrap_or("?"),
            cycle(b.cycle),
            b.day.map_or("?".into(), Day::iso),
            b.month_day.unwrap_or(0),
            b.trial,
            b.stopped,
            b.amounts.iter().map(|o| offer(o.amount, o.currency, o.cycle)).collect::<Vec<_>>().join(","),
            b.days.iter().map(|d| d.iso()).collect::<Vec<_>>().join(","),
            b.cards.iter().map(|c| format!("{} {} {}", c.brand(), c.kind.map_or("", |k| k.key()), c.last4())).collect::<Vec<_>>().join(",")
        )
    };
    Bill::read(&scan, Day::parse(f[1]).unwrap()).iter().map(one).collect::<Vec<_>>().join("|")
}
