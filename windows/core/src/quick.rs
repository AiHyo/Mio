use crate::brands;
use crate::day::Day;
use crate::icu::{Pattern, digit, words};
use crate::money::{self, Amount};
use crate::subscription::{Cycle, Unit};

/// 把一句话变成一个订阅，例如“健身房 300元 每季 1月19日”。认不出的留空，不猜。
#[derive(Clone, PartialEq, Debug)]
pub struct QuickLine {
    pub name: String,
    pub brand: Option<&'static str>,
    pub amount: Option<Amount>,
    pub currency: Option<&'static str>,
    pub cycle: Cycle,
    pub says_cycle: bool,
    pub day: Option<Day>,
    /// 写的是“每月 31 号”、这个月却没有 31 号时，记住原来说的几号
    pub month_day: Option<i64>,
}

/// 第三项是英文单词，只有紧挨着数字才算，免得 “Dollar Shave Club” 丢了名字
const CURRENCIES: [(&str, &str, &str); 10] = [
    ("TRY", r"₺|里拉|リラ|\bTRY\b|\bTL\b", r"lira\b"),
    ("EUR", r"€|欧元|歐元|ユーロ|\bEUR\b", r"euros?\b"),
    ("GBP", r"£|英镑|英鎊|ポンド|\bGBP\b", r"pounds?\b"),
    ("JPY", r"日元|日圆|日圓|日币|日幣|円|\bJPY\b", r"yen\b"),
    ("HKD", r"HK\$|港币|港幣|港元|\bHKD\b", ""),
    ("CAD", r"CA\$|加元|加币|加幣|\bCAD\b", ""),
    ("TWD", r"NT\$|新?[台臺][币幣]|\bTWD\b", ""),
    ("AUD", r"(?<![A-Z])A\$|澳元|澳币|澳幣|\bAUD\b", ""),
    ("CNY", r"[¥￥]|人民币|人民幣|块|塊|(?<![美日港加澳欧歐])元|\bCNY\b|\bRMB\b", r"yuan\b"),
    ("USD", r"\$|美元|美金|刀|ドル|\bUSD\b", r"dollars?\b|bucks?\b"),
];
const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const MONTH: &str = r"(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\b\.?";
/// 日期前面的 “renews on” 这类话，和日期一起取走
const LEAD: &str = r"(?:\b(?:next|renews?|due|charged|starts?|starting|from|on|the)\s)*";

/// 找到就取走，返回各个括号里的内容
fn take(text: &mut String, pattern: &str) -> Option<Vec<String>> {
    let m = Pattern::loose(pattern).first(text)?;
    text.replace_range(m.start..m.end, " ");
    Some(m.groups)
}
fn number(s: &str) -> i64 { s.chars().try_fold(0_i64, |n, c| Some(n * 10 + i64::from(digit(c)?))).filter(|_| !s.is_empty()).unwrap_or(0) }
fn month(name: &str) -> i64 { MONTHS.iter().position(|m| name.to_lowercase().starts_with(m)).unwrap() as i64 + 1 }

fn future(today: Day, month: i64, day: i64) -> Option<Day> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) { return None; }
    let year = today.parts().year;
    Some(Day::clamped(year, month, day)).filter(|d| *d >= today).or_else(|| Some(Day::clamped(year + 1, month, day)))
}
fn written(today: Day, month: i64, day: &str, year: &str) -> Option<Day> {
    let d = number(day);
    if !(1..=31).contains(&d) { return None; }
    if year.is_empty() { future(today, month, d) } else { Some(Day::clamped(number(year), month, d)) }
}

impl QuickLine {
    pub fn read(raw: &str, today: Day) -> Option<Self> {
        // 全角和别的文字里的数字都换成普通数字
        let plain: String = raw.chars().map(|c| digit(c).map_or(c, |d| char::from(b'0' + d))).collect();
        let mut text = format!(" {} ", words(&plain));
        if text.chars().count() <= 2 { return None; }
        let mut q = Self { name: String::new(), brand: None, amount: None, currency: None, cycle: Cycle::MONTHLY, says_cycle: false, day: None, month_day: None };

        // 服务名先换成占位符，免得 “1Password” 的 1 被当成金额
        let brand = brands::find(&text);
        if let Some((b, range)) = &brand {
            q.brand = Some(b.key);
            text.replace_range(range.clone(), "\u{1}");
        }
        q.read_cycle(&mut text);
        q.read_day(&mut text, today);
        q.read_amount(&mut text);

        for (code, pattern, _) in CURRENCIES { if code != "CNY" { take(&mut text, pattern); } }
        while take(&mut text, r"next (?:payment|charge)|renews? on|billed|下次(?:扣款|续费|續費|付款|结算|結算)(?:日期?)?|扣款|续费|續費|次回の?(?:お?支払い?|請求|更新)日?|[，,、：:。|]").is_some() {}
        text = text.replace('\u{1}', brand.map_or("", |(b, _)| b.title));
        q.name = words(&text).chars().take(40).collect();
        Some(q)
    }

    fn read_cycle(&mut self, text: &mut String) {
        let every = take(text, r"(?:每|毎|\bevery\s)\s?(\d{1,2})\s?(个?月|個月|[かヶカケ]月|months?|周|週間?|weeks?|年|years?)").or_else(|| take(text, r"(\d{1,2})\s?([かヶカケ]月|週間|年)(?:ごと|毎)"));
        if let Some(m) = every.filter(|m| number(&m[1]) > 0) {
            let unit = m[2].to_lowercase();
            let unit = if unit.contains('月') || unit.starts_with('m') {
                Unit::Month
            } else if unit.contains('年') || unit.starts_with('y') {
                Unit::Year
            } else {
                Unit::Week
            };
            (self.cycle, self.says_cycle) = (Cycle::new(number(&m[1]), unit), true);
            return;
        }
        let said = [
            (Cycle::HALF_YEARLY, r"[每毎]?半年(?:ごと|[付払]い?)?|semi-?annual(?:ly)?"),
            (Cycle::QUARTERLY, r"每季度?|季付|季度|四半期(?:ごと)?|quarterly|\bevery quarter\b|3 ay\b"),
            (Cycle::WEEKLY, r"[每毎][周週]|每星期|[周週]付|weekly|\b(?:every|per|a) week\b"),
            (Cycle::YEARLY, r"[每毎]年|年付|年払い|年額|[\/／]\s?年|yearly|annual(?:ly)?|[\/／]\s?(?:yr|year)\b|\b(?:every|per|a) year\b"),
            (Cycle::MONTHLY, r"每[个個]?月|毎月|月付|月払い|月額|[\/／]\s?月|monthly|[\/／]\s?(?:mo|month)\b|\b(?:every|per|a) month\b"),
        ];
        if let Some((cycle, _)) = said.iter().find(|(_, p)| take(text, p).is_some()) { (self.cycle, self.says_cycle) = (*cycle, true); }
    }

    fn read_day(&mut self, text: &mut String, today: Day) {
        if let Some(m) = take(text, r"(20\d\d)\s?[-\/.年]\s?(\d{1,2})\s?[-\/.月]\s?(\d{1,2})\s?日?") {
            let (y, mo, d) = (number(&m[1]), number(&m[2]), number(&m[3]));
            if (1..=12).contains(&mo) && (1..=31).contains(&d) && y <= 2040 { self.day = Some(Day::clamped(y, mo, d)); }
        } else if let Some(m) = take(text, r"(\d{1,2})\s?月\s?(\d{1,2})\s?[日号號]?") {
            self.day = future(today, number(&m[1]), number(&m[2]));
        } else if let Some(m) = take(text, r"(\d{1,3})\s?(?:天[后後]|日[后後])").or_else(|| take(text, r"\bin (\d{1,3}) days?\b")) {
            self.day = Some(today + number(&m[1]));
        } else if take(text, "[后後]天|明後日|あさって").is_some() {
            self.day = Some(today + 2);
        } else if take(text, &format!(r"明[天日]|{LEAD}\btomorrow\b")).is_some() {
            self.day = Some(today + 1);
        } else if take(text, &format!(r"今[天日]|{LEAD}\btoday\b")).is_some() {
            self.day = Some(today);
        } else if let Some(m) = take(text, &format!(r"{LEAD}\b{MONTH}\s(\d{{1,2}})(?:st|nd|rd|th)?(?!\d)(?:,?\s(20\d\d))?")) {
            self.day = written(today, month(&m[1]), &m[2], &m[3]);
        } else if let Some(m) = take(text, &format!(r"{LEAD}\b(\d{{1,2}})(?:st|nd|rd|th)?\s(?:of\s)?{MONTH}(?:,?\s(20\d\d))?")) {
            self.day = written(today, month(&m[2]), &m[1], &m[3]);
        } else if let Some(m) = take(text, r"(?<!\d)(\d{1,2})\s?[日号號](?!元)").or_else(|| take(text, &format!(r"{LEAD}\b(\d{{1,2}})(?:st|nd|rd|th)\b"))) {
            self.day = self.monthday(today, number(&m[1]));
        } else if let Some(m) = take(text, r"(?<![\d.\/])(\d{1,2})\/(\d{1,2})(?![\d.\/])") {
            // 1/8 分不清是 1 月 8 日还是 8 月 1 日，留空
            let (a, b) = (number(&m[1]), number(&m[2]));
            let (low, high) = (a.min(b), a.max(b));
            if (1..=12).contains(&low) && high <= 31 && (high > 12 || a == b) { self.day = future(today, low, high); }
        }
    }

    /// 这个月的几号，已经过了就算下个月
    fn monthday(&mut self, today: Day, d: i64) -> Option<Day> {
        if !(1..=31).contains(&d) { return None; }
        let p = today.parts();
        let this = Day::clamped(p.year, p.month, d);
        let found = if this < today { Day::clamped(p.year, p.month + 1, d) } else { this };
        if found.parts().day != d { self.month_day = Some(d); }
        Some(found)
    }

    fn read_amount(&mut self, text: &mut String) {
        let symbols = CURRENCIES.map(|c| c.1).join("|");
        let names = CURRENCIES.iter().map(|c| c.2).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("|");
        let digits = r"\d[\d,]*(?:\.\d{1,2})?";
        let before = text.clone();
        let Some(m) = take(text, &format!(r"(?:{symbols})\s?({digits})|({digits})\s?(?:{symbols}|{names})|(?<![\w.])({digits})(?![\w.])")) else { return };
        self.amount = m[1..].iter().find(|g| !g.is_empty()).and_then(|g| money::parse(g));
        let has = |s: &str, pattern: &str| !pattern.is_empty() && Pattern::loose(pattern).hits(s);
        self.currency = CURRENCIES.iter().find(|c| has(&m[0], c.1) || has(&m[0], c.2)).or_else(|| CURRENCIES.iter().find(|c| has(&before, c.1))).map(|c| c.0);
    }
}
