//! 一行字里能认出来的东西：金额、日期、周期。都带着在这行字里的位置
use std::sync::LazyLock;

use super::{Span, count, meet, patterns};
use crate::day::Day;
use crate::icu::{Pattern, numeric, plain, trim};
use crate::money::{self, Amount};
use crate::subscription::{Cycle, Unit};

#[derive(Clone)]
pub struct Price {
    pub amount: Amount,
    /// 空着是写了 $、¥ 这类几个国家都在用的符号，mark 记下是哪个
    pub currency: Option<&'static str>,
    pub mark: &'static str,
    /// 金额后面紧跟着的“/月”“每年”
    pub cycle: Option<Cycle>,
    /// 后面写着“+ 税”
    pub plus_tax: bool,
    /// 写成负数、打了折扣的
    pub minus: bool,
    /// 后面的字说明它不是要扣的那个
    pub other: bool,
    /// 两种读法的数字对得上
    pub sure: bool,
    pub range: Span,
}

#[derive(Clone)]
pub struct Moment {
    /// 1/8 这样分不清月和日的，两种都列着，月在前的放第一个
    pub days: Vec<Day>,
    /// 没写年份
    pub yearless: bool,
    pub slash: bool,
    /// “每月 31 日”里的 31
    pub month_day: Option<i64>,
    /// “从几号到几号”里的头和尾
    pub start: bool,
    pub end: bool,
    pub sure: bool,
    pub range: Span,
}

#[derive(Clone)]
pub struct Rhythm {
    pub cycle: Cycle,
    /// 说的是多久付一次钱，不是套餐叫什么
    pub billing: bool,
    pub range: Span,
}

const CODES: &str = "usd|eur|gbp|jpy|cny|rmb|try|tl|hkd|twd|ntd|cad|aud|nzd|sgd|krw|inr|thb|myr|rm|vnd|php|idr|rp|chf|sek|nok|dkk|pln|zl|czk|kc|huf|ft|ron|lei|uah|ils|aed|sar|brl|mxn|ars|clp|cop|zar|ngn|egp|rub|kr";
const SIGNS: &str = r"us\$|hk\$|nt\$|ca\$|au\$|nz\$|mx\$|sg\$|r\$|c\$|a\$|s\$|\$|€|£|¥|₺|₩|₹|฿|₫|₱|₽|₴|₪|₦";
const NUMBER: &str = r"\d{1,3}(?:[.,' ]\d{3})+(?:[.,] ?\d{1,2})?|\d+(?:[.,] ?\d{1,2})?";
static MONEY: LazyLock<Pattern> = LazyLock::new(|| {
    let after = plain("日元|日圆|円|圆|美元|美金|人民币|港币|港元|欧元|英镑|里拉|新台币|台币|加元|加币|澳元|澳币|新元|韩元|元|块|ドル|ユーロ|ポンド") + "|euros?|dollars?|pounds?|lira";
    let named = plain("人民币|新台币|台币|港币|美元|日元|欧元|英镑");
    Pattern::new(&format!(
        r"(?:(?<![a-z\d])((?:{CODES})(?![a-z])|{named}) ?)?(?:(?<![a-z\d.])((?:{SIGNS}) ?))?(?<![\d.,])({NUMBER})(?!\d|[.,][\da-z]?\d)(?: ?({SIGNS})(?! ?\d))?(?: ?(?:({CODES})(?![a-z])|({after})))?"
    ))
});
const KNOWN: &[(&str, &str)] = &[
    ("us$", "USD"), ("hk$", "HKD"), ("nt$", "TWD"), ("ca$", "CAD"), ("c$", "CAD"), ("au$", "AUD"), ("a$", "AUD"), ("nz$", "NZD"), ("mx$", "MXN"), ("sg$", "SGD"), ("s$", "SGD"), ("r$", "BRL"),
    ("€", "EUR"), ("£", "GBP"), ("₺", "TRY"), ("₩", "KRW"), ("₹", "INR"), ("฿", "THB"), ("₫", "VND"), ("₱", "PHP"), ("₽", "RUB"), ("₴", "UAH"), ("₪", "ILS"), ("₦", "NGN"),
    ("rmb", "CNY"), ("tl", "TRY"), ("ntd", "TWD"), ("rm", "MYR"), ("rp", "IDR"), ("zl", "PLN"), ("kc", "CZK"), ("ft", "HUF"), ("lei", "RON"),
    ("日元", "JPY"), ("日圆", "JPY"), ("円", "JPY"), ("圆", "JPY"), ("美元", "USD"), ("美金", "USD"), ("人民币", "CNY"), ("港币", "HKD"), ("港元", "HKD"), ("欧元", "EUR"), ("英镑", "GBP"), ("里拉", "TRY"), ("新台币", "TWD"), ("台币", "TWD"),
    ("加元", "CAD"), ("加币", "CAD"), ("澳元", "AUD"), ("澳币", "AUD"), ("新元", "SGD"), ("韩元", "KRW"), ("ドル", "USD"), ("ユーロ", "EUR"), ("ポンド", "GBP"), ("euro", "EUR"), ("euros", "EUR"), ("pound", "GBP"), ("pounds", "GBP"), ("lira", "TRY"), ("dollar", "USD"), ("dollars", "USD"),
];
patterns! {
    TAX = r"^ ?(?:\+|plus|excl(?:uding|\.)?|before|zzgl\.?|hors|ohne|不含|未含|另加)? ?(?:applicable )?(?:tax(?:es)?|vat|gst|mwst\.?|tva|iva|kdv|税)\b";
    TAXED = r"\+|plus|excl|before|zzgl|hors|ohne|不含|未含|另加|税别|税抜";
    OTHER = "^ ?(?:起(?![息始])|yerine(?![a-z])|~|から|(?:/ ?)?[a-z]{0,6}'?[dt][ae]n (?:baslayan|itibaren))";
    BEFORE = "(?<![a-z])(?:from|starting at|starts at|as low as|ab|des|a partir de|desde|instead of|statt|au lieu de) ?(?:only |just |nur )?$";
}

fn currency(sign: &str) -> Option<&'static str> { KNOWN.iter().find(|k| k.0 == sign).map(|k| k.1).or_else(|| money::COMMON.iter().chain(money::OTHERS).find(|c| c.eq_ignore_ascii_case(sign)).copied()) }

pub fn prices(s: &str, days: &[Moment]) -> Vec<Price> {
    let one = |m: crate::icu::Match| {
        let g = &m.groups;
        let signs: Vec<&str> = [&*g[1], &g[5], &g[6], trim(&g[2]), &g[4]].into_iter().filter(|x| !x.is_empty()).collect();
        let range = m.start..m.end;
        if signs.is_empty() || days.iter().any(|d| meet(&d.range, &range)) { return None; }
        let amount = amount(&g[3])?;
        let (lead, rest) = (&s[..m.start], &s[m.end..]);
        // “20 GB”“50% off” 里的不是钱；“kr”“$” 前面贴着减号的是退款或优惠
        if (g[5] == "ft" || g[5] == "kr") && signs.len() == 1 && rest.starts_with(char::is_alphabetic) { return None; }
        let currency = signs.iter().find_map(|x| currency(x));
        let mark = if currency.is_some() { "" } else { ["$", "¥", "kr"].into_iter().find(|x| signs.contains(x)).unwrap_or("元") };
        let number = |s: &str| s.ends_with(numeric);
        let minus = lead.strip_suffix('-').is_some_and(|l| !number(l) && !l.strip_suffix(' ').is_some_and(number));
        let near: String = rest.chars().take(14).collect();
        Some(Price {
            amount,
            currency,
            mark,
            cycle: unit_after(rest).or_else(|| unit_before(lead)),
            plus_tax: TAXED.hits(&near) && TAX.hits(rest),
            minus,
            // “¥24 起”“99 TL yerine”：起步价，或者被换掉的旧价
            other: OTHER.hits(rest) || BEFORE.hits(lead),
            sure: true,
            range,
        })
    };
    MONEY.all(s).into_iter().filter_map(one).collect()
}

/// 1,299.00、1.299,00、1 299,00、1'299.00 都是一千两百九十九。逗号或点后面正好三位的，算千分位
fn amount(raw: &str) -> Option<Amount> {
    let s = raw.replace(". ", ".").replace(", ", ",").replace([' ', '\''], "");
    let Some(cut) = s.rfind(['.', ',']) else { return if s.len() <= 9 { Amount::read(&s) } else { None } };
    let (head, tail) = (s[..cut].replace(['.', ','], ""), &s[cut + 1..]);
    if tail.len() == 3 { return if head.starts_with('0') { None } else { Amount::read(&(head + tail)) }; }
    if head.len() <= 9 { Amount::read(&format!("{head}.{tail}")) } else { None }
}

const NAMES: [&str; 12] = [
    "january|januar[iy]?|janv(?:ier)?|jan|ocak|oca|enero|ene|janeiro|gennaio|gen",
    "february|februar[iy]?|febrero|febbraio|feb|fevrier|fevereiro|fevr?|subat|sub",
    "march|marzo?|maerz|mart|mars|marco|maart|mar|mrt",
    "april|aprile|avril|avr|abril|abr|apr|nisan|nis",
    "may|mai|mayis|mayo|maio|maggio|mag|mei",
    "june|juni|juin|junio|junho|jun|haziran|haz|giugno|giu",
    "july|juli|juillet|juil|julio|julho|jul|temmuz|tem|luglio|lug",
    "august|augustus|aug|agustos|agu|aout|agosto|ago",
    "september|septembre|septiembre|setembro|settembre|sept|sep|set|eylul|eyl",
    "october|oktober|octobre|octubre|outubro|ottobre|oct|okt|out|ott|ekim|eki",
    "november|novembre|noviembre|novembro|nov|kasim|kas",
    "december|dezember|decembre|diciembre|dezembro|dicembre|dec|dez|dic|aralik|ara",
];
static WHOLE: LazyLock<Vec<Pattern>> = LazyLock::new(|| NAMES.iter().map(|n| Pattern::new(&format!("^(?:{n})$"))).collect());
fn month_number(name: &str) -> Option<i64> { WHOLE.iter().position(|p| p.hits(name)).map(|i| i as i64 + 1) }
fn dated(before: &str, after: &str) -> String { format!("{before}({}){after}", NAMES.join("|")) }

patterns! {
    YMD = r"(?<!\d)(20\d\d) ?[-/.年] ?(\d{1,2}) ?[-/.月] ?(\d{1,2})(?!\d)(?: ?日)?";
    MDY = dated("(?<![a-z])", r"\.? ?(\d{1,2})(?:st|nd|rd|th)?(?: ?, ?| )(20\d\d)(?!\d)");
    DMY = dated(r"(?<!\d)(\d{1,2})(?:st|nd|rd|th|er|\.|º)? ?(?:de |of )?", r"\.?,? ?(?:de |del )?(20\d\d)(?!\d)");
    DIGITS = r"(?<![\d./-])(\d{1,2}) ?([./-]) ?(\d{1,2}) ?\2 ?(20\d\d|\d\d)(?![\d/]|[.-]\d)";
    MD = dated("(?<![a-z])", r"\.? ?(\d{1,2})(?:st|nd|rd|th)?(?![\d:]|[.,]\d|,? ?20\d\d)");
    DM = dated(r"(?<![\d.,/:-])(\d{1,2})(?:st|nd|rd|th|\.)? ?(?:de |of )?", r"(?![a-z]|\.?,? ?(?:de |del )?20\d\d)");
    CJK = r"(?<![年\d])(\d{1,2}) ?月 ?(\d{1,2}) ?日";
    LATER = r"(?<![a-z])in (\d{1,3}) days?(?![a-z])|(?<!\d)(\d{1,3}) ?(?:天|日)(?:之?后|後)|(?:还有|还剩|剩余|剩|あと) ?(\d{1,3}) ?(?:天|日)|(\d{1,3}) gun (?:sonra|kaldi)|(?<![a-z])(\d{1,3}) days? (?:left|remaining|from now)";
    MONTHLY = r"每个?月 ?(\d{1,2}) ?[日号]|毎月 ?(\d{1,2}) ?日|(?<![a-z])(?:on|every) (?:the )?(\d{1,2})(?:st|nd|rd|th) (?:day )?(?:of (?:each|every|the) month|every month|monthly)|(?<![a-z])every month on the (\d{1,2})(?:st|nd|rd|th)";
}

pub fn moments(s: &str, today: Day) -> Vec<Moment> {
    let int = |s: &String| s.parse::<i64>().ok();
    let date = |y: Option<i64>, m: Option<i64>, d: Option<i64>| {
        let (y, m, d) = (y?, m?, d?);
        ((2000..=2060).contains(&y) && (1..=12).contains(&m) && (1..=Day::length(m, y)).contains(&d)).then(|| Day::new(y, m, d))
    };
    // 没写年份的，取今天或之后最近的那天
    let coming = |m: Option<i64>, d: Option<i64>| (0..=1).filter_map(|k| date(Some(today.parts().year + k), m, d)).find(|x| *x >= today);
    let mut found: Vec<Moment> = vec![];
    let mut add = |m: &crate::icu::Match, days: &[Option<Day>], set: &dyn Fn(&mut Moment)| {
        let mut days: Vec<Day> = days.iter().flatten().copied().collect();
        let range = m.start..m.end;
        if days.is_empty() || found.iter().any(|f| meet(&f.range, &range)) { return; }
        days.dedup();
        let mut one = Moment { days, yearless: false, slash: false, month_day: None, start: false, end: false, sure: true, range };
        set(&mut one);
        found.push(one);
    };
    for m in YMD.all(s) { add(&m, &[date(int(&m.groups[1]), int(&m.groups[2]), int(&m.groups[3]))], &|_| ()); }
    for m in MDY.all(s) { add(&m, &[date(int(&m.groups[3]), month_number(&m.groups[1]), int(&m.groups[2]))], &|_| ()); }
    for m in DMY.all(s) { add(&m, &[date(int(&m.groups[3]), month_number(&m.groups[2]), int(&m.groups[1]))], &|_| ()); }
    for m in DIGITS.all(s) {
        let (a, b, y) = (int(&m.groups[1]), int(&m.groups[3]), int(&m.groups[4]).map(|y| if y < 100 { 2000 + y } else { y }));
        // 用点隔开的总是日在前；斜杠和短横，美国月在前，别处日在前
        let slash = m.groups[2] != ".";
        if slash { add(&m, &[date(y, a, b), date(y, b, a)], &|x| x.slash = true); } else { add(&m, &[date(y, b, a)], &|_| ()); }
    }
    for m in CJK.all(s) { add(&m, &[coming(int(&m.groups[1]), int(&m.groups[2]))], &|x| x.yearless = true); }
    for m in MD.all(s) { add(&m, &[coming(month_number(&m.groups[1]), int(&m.groups[2]))], &|x| x.yearless = true); }
    for m in DM.all(s) { add(&m, &[coming(month_number(&m.groups[2]), int(&m.groups[1]))], &|x| x.yearless = true); }
    for m in LATER.all(s) { if let Some(n) = m.groups[1..].iter().find_map(int).filter(|n| *n < 800) { add(&m, &[Some(today + n)], &|_| ()); } }
    for m in MONTHLY.all(s) {
        if let Some(d) = m.groups[1..].iter().find_map(int).filter(|d| (1..=31).contains(d)) {
            let p = today.parts();
            let this = Day::clamped(p.year, p.month, d);
            add(&m, &[Some(if this < today { Day::clamped(p.year, p.month + 1, d) } else { this })], &|x| x.month_day = Some(d));
        }
    }
    found.sort_by_key(|m| m.range.start);
    found
}

static SPANS: LazyLock<Vec<(Cycle, Pattern)>> = LazyLock::new(|| {
    [
        (Cycle::HALF_YEARLY, r"semi-? ?annual(?:ly)?|half-? ?year(?:ly)?|bi-?annual(?:ly)?|(?:6|six)[ -]months?|halbjahr\w*|semestr\w+|(?:6|alti) ay\w*|6 mois|6 meses|[每毎]?半年[付度]?|[6六] ?个月|6 ?[かヶケカ]月"),
        (Cycle::QUARTERLY, r"quarter(?:ly|s)?|(?:3|three)[ -]months?|vierteljahr\w*|quartal\w*|trimestr\w+|(?:3|uc) ay\w*|3 mois|3 meses|kwartaal|[每毎]?季度?[付费]?|包季|[3三] ?个月|3 ?[かヶケカ]月|四半期"),
        (Cycle::YEARLY, r"annual(?:ly)?|annum|(?<!new )year(?:ly)?|yr|(?:12|twelve)[ -]months?|yil(?:lik)?|jahr(?:e|es|lich\w*)?|par an|/ ?ans?|1 an|un an|chaque annee|annee|annuel\w*|ano|anual\w*|anno|annual[ei]|jaar(?:lijks)?|(?:12|on iki) ay\w*|[每毎一包按1] ?年|年[付费度额間]|年払い?|12 ?个月|十二个月|12 ?[かヶケカ]月"),
        (Cycle::MONTHLY, r"month(?:ly)?|mo|mth|aylik|ay|monat(?:lich\w*)?|mois|mensuel\w*|al mes|por mes|cada mes|un mes|1 mes|/ ?mes|mensual\w*|mensal\w*|mese|mensile|maand(?:elijks)?|[每毎]个?月|月[付费额々]|月払い?|[包按] ?月|1 ?个月"),
        (Cycle::WEEKLY, r"week(?:ly)?|wk|hafta(?:lik)?|woche|wochentlich\w*|semaine|semana(?:l)?|settiman\w+|[每毎][周週]|周[付费]|按周"),
    ]
    .map(|(cycle, source)| {
        // 前半段是拉丁字母的写法，后半段是中文日文的
        let (latin, han): (Vec<&str>, Vec<&str>) = source.split('|').filter(|p| !p.is_empty()).partition(|p| p.chars().all(|c| (c as u32) < 0x2E80));
        (cycle, Pattern::words(&latin.join("|"), &han.join("|")))
    })
    .into()
});
const COUNTS: &[(&str, i64)] = &[
    ("two", 2), ("other", 2), ("second", 2), ("three", 3), ("third", 3), ("four", 4), ("six", 6), ("twelve", 12), ("zwei", 2), ("drei", 3),
    ("vier", 4), ("sechs", 6), ("deux", 2), ("trois", 3), ("quatre", 4), ("dos", 2), ("tres", 3), ("cuatro", 4), ("seis", 6), ("iki", 2),
    ("uc", 3), ("dort", 4), ("alti", 6), ("due", 2), ("tre", 3), ("quattro", 4), ("sei", 6), ("二", 2), ("两", 2), ("三", 3),
    ("四", 4), ("六", 6), ("十二", 12),
];
patterns! {
    EVERY = {
        let mut words: Vec<&str> = COUNTS.iter().map(|c| c.0).filter(|w| w.is_ascii()).collect();
        words.sort_unstable();
        String::from(r"(?<![a-z])(?:every|each|per|/|alle|her|tous les|cada|ogni) ?(\d{1,2}|")
            + &words.join("|")
            + r")[ -]?(month|mo|year|yr|week|ay|yil|hafta|monat|jahr|woche|mois|an|semaine|mes|ano|mese|anno)[a-z]*|(?:每|毎) ?(\d{1,2}|十二|[二两三四六]) ?(个?月|[かヶケカ]月|年|周|週)|(?:/|(?<=\D) ) ?(\d{1,2}) ?(ay|个月|months?|[かヶケカ]月|years?|年)"
    };
    /// 金额后面隔着的 “/”“per”“每”
    JOINT = r"^[ *]*(?:\((?:税[込别抜]|incl[^)]*|含税)\))? ?(?:/|per |a |an |for (?:another|one|1|a|the next) |each |every |par |pro |im |al |por |il |je |p\.|each)? ?";
    SLASHED = "^ ?/ ?(月|年|季|周|半年|m|y|q)(?![a-z])";
    /// “包年包月”是预付的统称，不是周期
    BOTH = "包年包月|包月包年|年付月付|月付年付|monthly(?:/| or | and )(?:annual(?:ly)?|yearly)|(?:annual|yearly)(?:/| or | and )monthly";
    /// “这个月”“去年”“头一年”说的是日子，不是多久付一次；“下一笔月付”是
    PASSING = "(?<![a-z])(?:this|current|next|first|rest of the|diesen?|ce|este|bu) $";
    /// 以前那笔是怎么付的，管不着下一笔
    BYGONE = "(?<![a-z])(?:last|past|previous|earlier this|letzte[nrs]?|vorherige[nrs]?|dernier|derniere|ultim[oa]|gecen|onceki) $";
    MANNER = r"(?:ly|annual[ei]?|lich\w*|lik|uel\w*|ual\w*|nsal\w*|nsile|lijks|iel\w*|nal[ei]?)$";
    PAYING = r"(?<![a-z])(?:billed|bills?|paid|pay|payable|charged|invoiced|renew(?:s|ed|ing)?|facture\w*|factur\w*|cobr\w*|zahl\w*|fatturat\w*)(?: [a-z$€£\d.,]+){0,2} ?$";
    PAID = r"^(?: olarak)? ?(?:billing|billed(?! (?:annual|year|quarter|month|week|every|once|semi|bi))|payments?|renewals?|charges?|invoic\w+|installments?|abgerechnet|zahl\w*|abrechnung|faturalandir\w*|odeme\w*|abbuchung)";
    OWN = "^(?:每?(?:半年|[月季年周])付|[月年]払い?|[包按] ?[月季年周])$";
    CONTINUOUS = "(?:连续|自动续费|按)$";
    TAIL = "^[ :]*(?:仅需|只需|只要|约|共|扣款|扣费|收取|自动扣款|费用|费|价格|料金|は|が|の|会费|会员费|利用料|fee|price|cost|total|payment|amount|at|-| )*[ :]*(?:约|仅)?$";
    YEARS = "^(?:y|jahr|an|ano|anno|年)";
    WEEKS = "^(?:w|hafta|sem|周|週)";
}

pub fn rhythms(s: &str, days: &[Moment]) -> Vec<Rhythm> {
    let mut list: Vec<Rhythm> = BOTH.all(s).iter().map(|m| Rhythm { cycle: Cycle::MONTHLY, billing: false, range: m.start..m.end }).collect();
    let mut add = |cycle: Cycle, range: Span| if !days.iter().any(|d| meet(&d.range, &range)) && !list.iter().any(|r| meet(&r.range, &range)) { list.push(Rhythm { cycle, billing: false, range }); };
    for m in EVERY.all(s) {
        let g: Vec<&String> = m.groups.iter().filter(|g| !g.is_empty()).collect();
        if g.len() < 3 { continue; }
        if let Some(n) = g[1].parse().ok().or_else(|| COUNTS.iter().find(|c| c.0 == g[1]).map(|c| c.1)).filter(|n| *n > 0) { add(span(n, g[2]), m.start..m.end); }
    }
    for (cycle, pattern) in SPANS.iter() { for m in pattern.all(s) { add(*cycle, m.start..m.end); } }
    list.retain(|r| {
        let (before, own) = (&s[..r.range.start], &s[r.range.clone()]);
        !(BOTH.hits(own) || BYGONE.hits(before) || PASSING.hits(before) && !MANNER.hits(own))
    });
    for r in &mut list {
        let (before, own, rest) = (&s[..r.range.start], &s[r.range.clone()], &s[r.range.end..]);
        r.billing = PAYING.hits(before) || PAID.hits(rest) || OWN.hits(own) || CONTINUOUS.hits(before) && count(&plain(own)) <= 3;
    }
    list.sort_by_key(|r| r.range.start);
    list
}

fn span(n: i64, unit: &str) -> Cycle {
    if YEARS.hits(unit) {
        Cycle::new(n, Unit::Year)
    } else if WEEKS.hits(unit) {
        Cycle::new(n, Unit::Week)
    } else if n == 12 {
        Cycle::YEARLY
    } else {
        Cycle::new(n, Unit::Month)
    }
}

/// 金额前面紧挨着的周期：“每年 NT$650”“月額 600 円”“每 3 个月扣费 45 元”“billed annually at $96”
fn unit_before(lead: &str) -> Option<Cycle> { rhythms(lead, &[]).last().filter(|r| TAIL.hits(&lead[r.range.end..])).map(|r| r.cycle) }

/// 金额后面紧跟着的周期：“/月”“per month”“/ 3 ay”“每年”
pub fn unit_after(rest: &str) -> Option<Cycle> {
    if let Some(m) = SLASHED.first(rest) {
        return Some(match &*m.groups[1] {
            "月" | "m" => Cycle::MONTHLY,
            "季" | "q" => Cycle::QUARTERLY,
            "周" => Cycle::WEEKLY,
            "半年" => Cycle::HALF_YEARLY,
            _ => Cycle::YEARLY,
        });
    }
    let joint = JOINT.first(rest)?;
    rhythms(rest, &[]).first().filter(|r| r.range.start <= joint.end).map(|r| r.cycle)
}
