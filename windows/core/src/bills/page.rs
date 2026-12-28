use std::collections::BTreeSet;
use std::sync::LazyLock;

use super::scan::{self, Area, Scan, Scrap};
use super::{Moment, Price, Reading, Rhythm, Span, Word, Word::*, count, facts, least, meet, most, patterns};
use crate::day::Day;
use crate::icu::{Pattern, numeric, plain};
use crate::subscription::Cycle;

/// 一整页：两种读法合成一格一格的，判断每个金额和日期是什么，再决定填哪个
pub struct Page {
    pub today: Day,
    pub cells: Vec<Cell>,
    pub line: f64,
    /// 这一页上只写了 ¥、$、元的，当作哪种货币。没有把握的不在里面
    pub marks: Vec<(&'static str, &'static str)>,
    close: Vec<(Area, Vec<String>)>,
}

pub struct Cell {
    pub area: Area,
    pub raw: String,
    /// 第一个是主要听的那一遍
    pub reads: Vec<Reading>,
    /// 另一遍的原文和里面的数字，核对用。没有另一遍就空着
    pub other: String,
    pub numbers: Option<Vec<String>>,
    pub prices: Vec<Sum<Price>>,
    pub days: Vec<Sum<Moment>>,
    pub beats: Vec<Rhythm>,
    /// 劝人换套餐、买别的，里面的价格和周期都不算
    pub pitch: bool,
}

/// 一个金额或日期，和它在各种读法里的位置
#[derive(Clone)]
pub struct Sum<V> {
    pub value: V,
    pub spots: Vec<(usize, Span)>,
    pub role: Option<Word>,
    pub weight: i32,
    pub cell: usize,
    pub trial: bool,
    pub rough: bool,
}
impl<V> Sum<V> {
    fn new(value: V, read: usize, range: Span) -> Self { Self { value, spots: vec![(read, range)], role: None, weight: 0, cell: 0, trial: false, rough: false } }
    pub fn ahead(&self) -> bool { self.role.is_some_and(Word::ahead) }
}
impl Sum<Moment> {
    /// 有今天或以后的日子
    pub fn coming(&self, today: Day) -> bool { self.value.days.iter().any(|d| *d >= today) }
}

impl Cell {
    pub fn plain(&self) -> bool { self.prices.is_empty() && self.days.is_empty() }
    pub fn says(&self, p: &Pattern) -> bool { self.reads.iter().any(|r| p.hits(&r.text)) }
    pub fn size(&self) -> usize { count(&self.raw) }
    pub fn numbered(&self) -> bool { self.raw.contains(numeric) }
}

fn is_han(c: char) -> bool { c as u32 > 0x2E7F }
/// 这一行主要是中文日文
pub fn cjk(s: &str) -> bool {
    let n = s.chars().filter(|c| ('\u{3041}'..='\u{9FFF}').contains(c)).count();
    n > 1 || n == 1 && count(s) <= 8
}
fn pick(texts: &[String; 2]) -> &str { if cjk(&texts[0]) || texts[1].is_empty() { &texts[0] } else { &texts[1] } }
/// 一行字里的数，一段一段的：“1,299.00” 是 1、299、00
fn numbers(s: &str) -> Vec<String> { s.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).map(Into::into).collect() }
/// 同样的几段数字，按同样的顺序挨在一起
fn backs(all: &[String], own: &[String]) -> bool { own.is_empty() || all.windows(own.len()).any(|w| w == own) }
fn middle(mut heights: Vec<f64>) -> f64 {
    heights.sort_by(f64::total_cmp);
    heights.get(heights.len() / 2).copied().unwrap_or(16.)
}

patterns! {
    UNFINISHED = "(?:,|(?<![a-z])(?:on|at|of|for|by|the|a|an|to|until|from|is|and|or|will|be|with|your|per|in|am|der|die|das|und|le|la|les|et|de|du|el|y|il|ve|icin|our))$";
    ENDED = r#"[.。!！?？:：;；]["”')）]?$"#;
    BEGINS = r"^(?:[a-z]|\d|[$€£¥₺]|(?:us|nt|hk)\$)";
    DATEHEAD = r"(?:[a-z]{3,9}\.? \d{1,2},?|年|月|\d[-/])$";
    DATETAIL = r"^(?:20\d\d|\d{1,2})(?!\d)";
    /// 只收别的语言里没有的词：Mon 也是英文的星期一，mes 也是西班牙语的月
    EUROPEAN = "(?<![a-z])(?:abonnements?|prelevements?|prochain[a-z]*|votre|vos|facturation|paiements?|souscription|nachste[a-z]*|zahlung[a-z]*|rechnung[a-z]*|kundigen|ihr[a-z]*|verlanger[a-z]*|konto|abbonament[oi]|pagament[oi]|prossim[oa]|rinnov[a-z]+|assinaturas?|pagamentos?|cobranca|proxima|renovacao|betaling[a-z]*|volgende|abonelik[a-z]*|odeme[a-z]*|yenile[a-z]*|sonraki)(?![a-z])";
    SPANISH = "(?<![a-z])(?:suscripcion(?:es)?|pagos?|proximo|renovacion|factura[a-z]*|tu|cuenta|cobro|cancelar)(?![a-z])";
    ENGLISH = "(?<![a-z])(?:your|next|billing|payments?|subscriptions?|renews?|invoices?|account|cancel|due)(?![a-z])";
    /// 写着“切换到”“升级到”“限时特惠”的
    PITCH = String::from(r"(?<![a-z])(?:(?:switch|change|upgrade|move|go) to|save (?:with|up to|\d+ ?%|[$€£]\d)|try [a-z]+ (?:[a-z]+ )?(?:for|free)|explore|compare|see (?:all )?plans|limited[- ]time|special offer|most popular|recommended for you|you (?:may|might) also like|gecis yap[a-z]*|yukselt[a-z]*|wechseln|upgraden|passer (?:a|au)|cambia[r]? a|passa a)(?![a-z])|")
        + &plain("限时特惠|切换(?:到|为|成|至)|改为年付|升级(?:到|为|至)|升级年付|换成年付|开通年|立即升级|更划算|変更(?:も|が)可能|に変更する|への変更|比較する");
    OTHERS = String::from(r"(?<![a-z])(?:(?:explore |see |compare |view |all )?other plans|more plans|available plans|change (?:your )?plan|upgrade options|you (?:may|might) also like|recommended|diger planlar|weitere (?:tarife|plane)|andere tarife|autres (?:offres|formules)|otros planes|altri piani|(?:want|need) (?:to |more |an? )(?!cancel|stop|pause|leave|change|update|pay|end)[^?]{1,40}\?)(?![a-z])|")
        + &plain("(?:想|需要)(?!.{0,6}(?:取消|退订|解约|暂停|停止|帮助|发票|客服|联系|修改|更换))[^?。]{1,16}[?]$|其他套餐|更多套餐|更多方案|其他方案|推荐套餐|升级套餐|为你推荐|猜你喜欢|アップグレードの候補|他のプラン|その他のプラン|おすすめ");
    /// 说的是银行卡：自己这格写着卡号，或者旁边、上面那格写着
    BANKCARD = String::from(r"(?<![a-z])(?:visa|master ?card|amex|american express|unionpay|union pay|jcb|discover|maestro|(?:credit|debit|bank) card|card (?:ending|number|expir[a-z]*|details|on file)|ending in|kredi karti[a-z]*|banka karti[a-z]*|kreditkarte|carte (?:bancaire|bleue|de credit)|tarjeta(?: de (?:credito|debito))?|cartao de credito|carta di credito)(?![a-z])|[•*·.]{2,} ?\d{4}(?!\d)|")
        + &plain("银行卡|信用卡|储蓄卡|借记卡|尾号|卡号|カード番号|クレジットカード|カード有効期限");
    ABOUT = String::from("(?<![a-z])(?:subscriptions?|plan|membership|service|domain|licen[cs]e|trial|renew[a-z]*|access|abonelik|uyelik|abo|abonnement|suscripcion|assinatura|abbonamento)(?![a-z])|")
        + &plain("订阅|会员|套餐|服务|域名|试用|续费|サブスク|会員|プラン");
    SMUDGED = "^[1il|7ノ丿] ?(月|年|季|周|mo|month|yr|year)$";
}
pub static CLOCK: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\d{1,2}:\d{2}"));
/// 预估的、到今天为止累计的，最后扣多少还不知道。“预计扣款”不算，那是排好的下一次
static ROUGH: LazyLock<Pattern> = LazyLock::new(|| Pattern::words(r"estimate[ds]?|est\.|projected|forecast(?:ed)?|(?:month|year)-to-date|so far|unbilled|accrued|geschatzt[a-z]*|hochrechnung|estime[es]*|estimad[oa]s?|stimat[oaie]|tahmini", "预估|估算|暂估|累计|本月至今|预计(?:费用|账单|总额|支出|消费)|見込み|概算"));

impl Page {
    pub fn new(scan: &Scan, today: Day) -> Self {
        let cells: Vec<Cell> = unwrap(merge(&sharpen(scan)))
            .into_iter()
            .map(|(area, texts)| {
                // 有中日文的一行只听中文那一遍，拉丁那一遍会把汉字编成别的数；没有的反过来，中文那一遍常把英文拼错。另一遍都只用来核对数字
                let han = cjk(&texts[0]);
                let (text, other) = if han || texts[1].is_empty() { (&texts[0], &texts[1]) } else { (&texts[1], &texts[0]) };
                // 细细的 i 常常漏掉，只有 iCloud+ 会写成这样
                let raw = if text.starts_with("Cloud+") { format!("i{text}") } else { scan::latin(text) };
                let (main, check) = (scan::mend(plain(&raw)), scan::mend(plain(other)));
                let second = (!han && !check.is_empty() && check != main).then(|| Reading::new(check.clone(), today));
                let reads: Vec<Reading> = std::iter::once(Reading::new(main, today)).chain(second).collect();
                let numbers = (!check.is_empty()).then(|| numbers(&check));
                let pitch = reads.iter().any(|r| PITCH.hits(&r.text));
                Cell { area, raw, reads, other: check, numbers, prices: vec![], days: vec![], beats: vec![], pitch }
            })
            .collect();
        let line = middle(cells.iter().map(|c| c.area.h).collect());
        let close = scan.close.iter().map(|c| (c.area, numbers(&plain(&c.text)))).collect();
        let mut page = Self { today, cells, line, marks: vec![], close };
        let all = 0..page.cells.len();
        all.clone().for_each(|i| page.gather(i));
        page.order_slashes();
        page.suggest();
        page.marks = page.guess();
        all.clone().for_each(|i| page.weigh(i));
        all.clone().for_each(|i| page.lend(i));
        all.for_each(|i| page.tie(i));
        page
    }

    /// 两种读法对一遍：都有的合成一个；只有一边有的，看另一边的数字、放大再看的那一眼对不对得上
    fn gather(&mut self, i: usize) {
        let cell = &self.cells[i];
        let looks: Vec<&Vec<String>> = self.close.iter().filter(|c| c.0.row_overlap(cell.area) > 0.5 && c.0.column_overlap(cell.area) > 0.5).map(|c| &c.1).collect();
        let prices = pair(cell, &looks, |r| &r.prices, |p| &p.range, |a, b| a.amount == b.amount, join, |p| p.sure = false);
        let days = pair(cell, &looks, |r| &r.moments, |m| &m.range, |a, b| a.days == b.days, |a, b| (a.start, a.end) = (a.start || b.start, a.end || b.end), |m| m.sure = false);
        // 认错的字不会碰巧拼成“按年付”，哪一遍看出来了就听哪一遍
        let beats: Vec<&Vec<Rhythm>> = cell.reads.iter().map(|r| &r.rhythms).collect();
        let beats = beats.iter().find(|b| b.iter().any(|r| r.billing)).or_else(|| beats.iter().find(|b| !b.is_empty())).map_or(vec![], |b| (*b).clone());
        let cell = &mut self.cells[i];
        (cell.prices, cell.days, cell.beats) = (prices, days, beats);
    }

    /// 01/08/2027 是一月还是八月：看页面上别的日期是怎么写的，再看哪种读法和以前的扣款日合得上
    fn order_slashes(&mut self) {
        let Some(month_first) = self.month_first() else { return };
        for d in self.cells.iter_mut().flat_map(|c| &mut c.days) { if d.value.slash && d.value.days.len() == 2 { d.value.days = vec![d.value.days[usize::from(!month_first)]]; } }
    }
    fn month_first(&self) -> Option<bool> {
        let slashed = || self.cells.iter().enumerate().flat_map(|(i, c)| c.reads.iter().flat_map(move |r| r.moments.iter().filter(|m| m.slash).map(move |m| (i, r, m))));
        if !slashed().any(|(_, _, m)| m.days.len() == 2) { return None; }
        // 只剩一种读法的，看它是月在前还是日在前
        let mut known = None;
        for (_, r, m) in slashed().filter(|s| s.2.days.len() == 1) {
            let n: Vec<i64> = r.text[m.range.clone()].split(|c: char| !numeric(c)).filter_map(|n| n.parse().ok()).collect();
            if n.len() != 3 || n[0] == n[1] { continue; }
            let first = n[1] > 12;
            if known.is_some_and(|k| k != first) { return None; }
            known = Some(first);
        }
        if known.is_some() { return known; }
        // 写明了是上次扣款的都该在今天之前，写明了是下次的都在今天之后，而且是同一号
        let (mut past, mut next) = (vec![], vec![]);
        for (i, r, m) in slashed().filter(|s| s.2.days.len() == 2) {
            let role = r.role(&m.range).or_else(|| self.tag(i, false).and_then(|t| self.label(t)));
            if role == Some(Past) { past.push(&m.days); } else if role.is_some_and(Word::ahead) { next.push(&m.days); }
        }
        let fits = |k: usize| !past.is_empty() && !next.is_empty() && past.iter().all(|p| p[k] <= self.today) && next.iter().all(|n| n[k] > self.today && past.iter().any(|p| p[k].parts().day == n[k].parts().day));
        if fits(0) != fits(1) { return Some(fits(0)); }
        // 法语、德语这些页面都是日在前。西班牙语例外：美国的西班牙语页面跟着美国写
        let said = |p: &Pattern| self.cells.iter().flat_map(|c| &c.reads).filter(|r| p.hits(&r.text)).count();
        let (local, spanish) = (said(&EUROPEAN), said(&SPANISH));
        let foreign = local + spanish > 2 && local + spanish > said(&ENGLISH) * 2 && (spanish == 0 || !self.cells.iter().any(|c| c.raw.contains('$') || c.raw.contains("USD")));
        foreign.then_some(false)
    }

    // 旁边的标签

    pub fn row(&self, i: usize) -> Vec<usize> { (0..self.cells.len()).filter(|k| *k != i && self.cells[*k].area.row_overlap(self.cells[i].area) > 0.5).collect() }
    /// 能当标签的一格：没有数，也不是一句话。说“不相干”的要更短，免得把一句介绍当成标签
    pub fn label(&self, i: usize) -> Option<Word> {
        let c = &self.cells[i];
        if !c.plain() || c.size() > 60 { return None; }
        c.reads.iter().find_map(Reading::label).filter(|w| w.good() || self.brief(i))
    }
    pub fn brief(&self, i: usize) -> bool {
        let s = &self.cells[i].raw;
        count(s) <= if s.contains(is_han) { 14 } else { 30 } && !s.ends_with(['.', '。'])
    }

    /// 同一行左边最近的那格
    pub fn left(&self, i: usize) -> Option<usize> {
        let edge = self.cells[i].area.x + self.line * 0.3;
        most(self.row(i).into_iter().filter(|k| self.cells[*k].area.right() <= edge && self.cells[*k].size() > 2), |k| self.cells[*k].area.right())
    }
    fn aligned(&self, a: usize, b: usize) -> bool {
        let (a, b) = (self.cells[a].area, self.cells[b].area);
        (a.x - b.x).abs() < self.line || (a.right() - b.right()).abs() < self.line || a.column_overlap(b) > 0.6
    }
    pub fn above(&self, i: usize) -> Option<usize> {
        let edge = self.cells[i].area.y + self.line * 0.35;
        most((0..self.cells.len()).filter(|k| *k != i && self.cells[*k].area.bottom() <= edge && self.aligned(*k, i)), |k| self.cells[*k].area.bottom())
    }
    pub fn below(&self, i: usize) -> Option<usize> {
        let edge = self.cells[i].area.bottom() - self.line * 0.35;
        least((0..self.cells.len()).filter(|k| *k != i && self.cells[*k].area.y >= edge && self.aligned(*k, i)), |k| self.cells[*k].area.y)
    }
    pub fn gap(&self, upper: usize, lower: usize) -> f64 { self.cells[lower].area.y - self.cells[upper].area.bottom() }
    /// 正上方那格，隔得不远才算
    pub fn over(&self, i: usize, lines: f64) -> Option<usize> { self.above(i).filter(|k| self.gap(*k, i) < self.line * lines) }

    /// 管着这一格的标签在哪一格：左边、正上方、表头，都没有再看正下方
    fn tag(&self, i: usize, money: bool) -> Option<usize> {
        let cells = &self.cells;
        if let Some(l) = self.left(i).filter(|l| self.label(*l).is_some()) { return Some(l); }
        // 表头，或者同一列里上面那一行：表格的行距可以很宽
        let roomy = |up: usize| !cells[up].plain() || self.label(up).is_some() && self.row(up).into_iter().filter(|k| cells[*k].plain() && self.brief(*k)).count() >= 2 && self.row(i).len() >= 2;
        let (mut at, mut steps) = (i, 0);
        while let Some(up) = self.above(at) {
            if self.gap(up, at) >= self.line * if steps == 0 && !roomy(up) { 2.2 } else { 4. } || steps >= 60 { break; }
            // 一行一行“标签 —— 值”往下排的，上面那个值有自己的标签。自己的标签不认识，也不能借上面的
            if self.left(i).is_some() && self.left(up).is_some_and(|own| self.label(own).is_some()) && (!cells[up].plain() || !cells[up].beats.is_empty() || cells[up].numbered()) { break; }
            // 日期下面另起一行写着几点几分的，跳过去；一列里都是金额的，往上找表头
            let same = if money { !cells[up].prices.is_empty() } else { cells[up].says(&CLOCK) || !cells[up].days.is_empty() };
            if same {
                (at, steps) = (up, steps + 1);
                continue;
            }
            // “下次付款”下面金额、日期叠着写的，隔着一个也认
            if !cells[up].plain() && self.gap(up, at) < self.line * 1.3 && let Some(top) = self.over(up, 1.6) && self.label(top).is_some_and(Word::good) { return Some(top); }
            if self.label(up).is_none() { break; }
            // 字在数的下面、一组一组往下排的，上面这个标签是上一组的
            if steps == 0 && let Some(over) = self.above(up) && !cells[over].plain() && self.gap(over, up) < self.gap(up, i) * 0.6 && self.gap(up, i) - self.gap(over, up) > self.line * 0.3 { break; }
            return Some(up);
        }
        // “Usage: 1.2 TB”自己带着数，说的是它自己，不是上面这个
        self.below(i).filter(|d| self.label(*d).is_some() && self.brief(*d) && !cells[*d].numbered() && self.gap(i, *d) < self.line.max(cells[i].area.h) * 0.9)
    }

    /// “其他套餐”“升级推荐”这种标题下面的价格，都不是现在订的
    fn suggest(&mut self) {
        for i in 0..self.cells.len() {
            let head = &self.cells[i];
            if !head.plain() || head.size() >= 40 || !head.says(&OTHERS) { continue; }
            let top = head.area;
            self.cells[i].pitch = true;
            let mut end = top.bottom();
            let mut under: Vec<usize> = (0..self.cells.len()).filter(|k| self.cells[*k].area.y > top.y + self.line * 0.5 && self.cells[*k].area.x > top.x - self.line * 2.).collect();
            under.sort_by(|a, b| self.cells[*a].area.y.total_cmp(&self.cells[*b].area.y));
            for k in under {
                let c = &mut self.cells[k];
                if c.area.y - end >= self.line * 2.6 || c.area.h >= top.h * 1.5 && c.plain() { break; }
                c.pitch = true;
                end = end.max(c.area.bottom());
            }
        }
    }

    // 是什么、有多可靠

    fn weigh(&mut self, i: usize) {
        if self.cells[i].plain() { return; }
        let (cell, today) = (&self.cells[i], self.today);
        let own = |spots: &[(usize, Span)]| spots.iter().find_map(|(r, at)| cell.reads[*r].role(at));
        let (mut days, mut prices) = (cell.days.clone(), cell.prices.clone());
        for k in 0..days.len() {
            let coming = days[k].value.days.iter().any(|d| *d > today);
            let mut role = own(&days[k].spots).or_else(|| self.tag(i, false).and_then(|t| self.label(t)));
            // “第一笔 1 月 21 日扣”：还没到的第一笔，就是下一笔
            if role == Some(Once) && coming { role = Some(Next); }
            if days[k].spots.iter().any(|(r, at)| cell.reads[*r].began(at)) { role = Some(Past); }
            // 银行卡的有效期、推荐的别的套餐，都不是这个订阅的日子
            if matches!(role, Some(Expiry | Due)) && self.plastic(i) || cell.pitch { role = Some(Aside); }
            // 一段账期：已经开始的，头不算；还没开始的，到开头那天才扣，尾也不算
            if days[k].value.start { role = Some(if coming { Expiry } else { Past }); }
            if days[k].value.end && k > 0 && days[k - 1].value.start && days[k - 1].value.days.iter().any(|d| *d > today) { role = Some(Past); }
            let trial = role == Some(Trial)
                || days[k].spots.iter().any(|(r, at)| {
                    let r = &cell.reads[*r];
                    let part = r.clause(at);
                    r.words.iter().any(|w| w.word == Trial && meet(&w.range, &part))
                });
            let d = &mut days[k];
            (d.cell, d.role, d.trial) = (i, role, trial);
        }
        let past = std::iter::once(i).chain(self.row(i)).any(|c| self.cells[c].days.iter().any(|d| d.value.days.iter().all(|x| *x < today)) || self.label(c) == Some(Past));
        let near = self.tag(i, true);
        for k in 0..prices.len() {
            // 到期、出账说的是日期，和金额是什么没关系
            let role = own(&prices[k].spots).filter(|w| !matches!(w, Expiry | Statement)).or_else(|| near.and_then(|t| self.label(t)));
            let cycle = prices[k].value.cycle.or_else(|| self.follow(i)).or_else(|| near.filter(|t| self.cells[*t].beats.len() == 1).map(|t| self.cells[t].beats[0].cycle));
            // 自己这半句，或者它的标签，写着是估的
            let rough = prices[k].spots.iter().any(|(r, at)| ROUGH.hits(&cell.reads[*r].text[cell.reads[*r].clause(at)])) || near.is_some_and(|t| self.cells[t].says(&ROUGH));
            let p = &mut prices[k];
            (p.cell, p.role, p.value.cycle, p.rough) = (i, role, cycle, rough);
            p.weight = if p.value.amount == Default::default() || p.value.minus || p.value.other || cell.pitch { 0 } else { weight(role, cycle.is_some(), past) };
        }
        (self.cells[i].days, self.cells[i].prices) = (days, prices);
    }

    fn plastic(&self, i: usize) -> bool {
        let c = &self.cells[i];
        if c.says(&ABOUT) { return false; }
        c.says(&BANKCARD)
            || [self.left(i), self.over(i, 1.2)].into_iter().flatten().any(|k| {
                let c = &self.cells[k];
                c.size() < 60 && c.plain() && c.reads.iter().any(|r| BANKCARD.hits(&r.text) && !ABOUT.hits(&r.text))
            })
    }

    /// 同一行里，金额写明了是续费的，旁边那个将来的日子就是续费日
    fn lend(&mut self, i: usize) {
        let role = std::iter::once(i).chain(self.row(i)).flat_map(|k| &self.cells[k].prices).find(|p| p.ahead() && p.weight >= 9).and_then(|p| p.role);
        let today = self.today;
        for d in &mut self.cells[i].days { if d.role.is_none() && d.value.days.iter().any(|x| *x > today) { d.role = role; } }
    }

    /// 和下次扣款日写在同一句、同一行的金额，就是要扣的那个，比别处的都可信
    fn tie(&mut self, i: usize) {
        let c = &self.cells[i];
        if c.prices.is_empty() || c.pitch { return; }
        let next = |d: &Sum<Moment>| d.ahead() && d.coming(self.today);
        let beside = self.row(i).into_iter().any(|k| self.cells[k].days.iter().any(next));
        let whole = c.prices.len() == 1 && c.days.iter().any(next);
        let tied: Vec<bool> = c
            .prices
            .iter()
            .map(|p| {
                let near = || {
                    p.spots.iter().any(|(r, at)| {
                        let part = c.reads[*r].clause(at);
                        c.days.iter().any(|d| d.coming(self.today) && (d.ahead() || d.role == p.role) && d.spots.iter().any(|s| s.0 == *r && meet(&s.1, &part)))
                    })
                };
                p.weight >= 3 && (p.ahead() || matches!(p.role, None | Some(Price | Total))) && (whole || beside || near())
            })
            .collect();
        for (p, tied) in self.cells[i].prices.iter_mut().zip(tied) { if tied { p.weight = 12; } }
    }

    /// 金额独占一格时，“每月”写在右边或下面那一格
    fn follow(&self, i: usize) -> Option<Cycle> {
        let c = &self.cells[i];
        if c.prices.len() != 1 || !c.days.is_empty() { return None; }
        let b = c.area;
        let next = least(self.row(i).into_iter().filter(|k| self.cells[*k].area.x >= b.right() - self.line * 0.3 && self.cells[*k].area.x - b.right() < self.line.max(b.h)), |k| self.cells[*k].area.x);
        let under = self.below(i).filter(|k| self.gap(i, *k) < self.line * 0.9);
        if let Some(u) = [next, under].into_iter().flatten().flat_map(|k| &self.cells[k].reads).find_map(|r| facts::unit_after(&r.text)) { return Some(u); }
        // 大字的价格后面，小字的“/ 月”常被认成“1月”“I月”
        let next = &self.cells[next?];
        if next.area.h >= b.h * 0.85 { return None; }
        facts::unit_after(&format!("/{}", SMUDGED.first(&next.reads[0].text)?.groups[1]))
    }
}

fn weight(role: Option<Word>, cycled: bool, past: bool) -> i32 {
    match role {
        Some(Next) => 10,
        Some(Renew) => 9,
        Some(Due) => if past { 2 } else { 9 },
        Some(Once | Aside | Tax | Trial) => 0,
        Some(Past) => 2,
        Some(Total) => if past { 2 } else if cycled { 9 } else { 6 },
        _ if cycled => if past && role.is_none() { 4 } else { 8 },
        _ if past => 2,
        Some(Price) => 7,
        _ => 3,
    }
}

fn join(a: &mut Price, b: &Price) {
    a.cycle = a.cycle.or(b.cycle);
    (a.plus_tax, a.minus, a.other) = (a.plus_tax || b.plus_tax, a.minus && b.minus, a.other || b.other);
    if a.currency.is_none() {
        a.currency = b.currency;
        if b.currency.is_none() && a.mark.is_empty() { a.mark = b.mark; }
    } else if b.currency.is_some() && a.currency != b.currency {
        a.currency = None;
    }
}

fn pair<V: Clone>(cell: &Cell, looks: &[&Vec<String>], facts: impl Fn(&Reading) -> &Vec<V>, range: impl Fn(&V) -> &Span, same: impl Fn(&V, &V) -> bool, join: impl Fn(&mut V, &V), doubt: impl Fn(&mut V)) -> Vec<Sum<V>> {
    let reads = &cell.reads;
    let mut list: Vec<Sum<V>> = facts(&reads[0]).iter().map(|v| Sum::new(v.clone(), 0, range(v).clone())).collect();
    let first = list.len();
    let mut alone: BTreeSet<usize> = (0..first).collect();
    for v in reads.get(1).map_or(&[][..], |r| facts(r)) {
        if let Some(k) = alone.iter().copied().find(|k| same(&list[*k].value, v)) {
            alone.remove(&k);
            join(&mut list[k].value, v);
            list[k].spots.push((1, range(v).clone()));
        } else {
            alone.insert(list.len());
            list.push(Sum::new(v.clone(), 1, range(v).clone()));
        }
    }
    // 同一处两遍读得不一样长：“36.90”和“36”，听主要的那遍
    let own = |s: &Sum<V>| numbers(&reads[s.spots[0].0].text[s.spots[0].1.clone()]);
    for k in alone.clone().into_iter().rev() {
        let mine = own(&list[k]);
        if list[k].spots[0].0 == 1 && list[..first].iter().any(|s| own(s).len() > mine.len() && backs(&own(s), &mine)) {
            list.remove(k);
            alone = alone.into_iter().filter(|x| *x != k).map(|x| if x > k { x - 1 } else { x }).collect();
        }
    }
    let Some(check) = &cell.numbers else { return list };
    let base = numbers(&reads[0].text);
    let mut weak = vec![];
    for k in alone {
        if reads.len() == 1 && *check == base { continue; }
        let mine = own(&list[k]);
        let other = if list[k].spots[0].0 == 0 { check } else { &base };
        if !backs(other, &mine) && !looks.iter().any(|l| backs(l, &mine)) {
            doubt(&mut list[k].value);
            weak.push(k);
        }
    }
    // 已经再看过一眼、还是对不上，又有别的数对上了的，就是认错的
    if !looks.is_empty() && weak.len() < list.len() { for k in weak.into_iter().rev() { list.remove(k); } }
    list
}

/// 放大再看的那一眼更清楚：数字和原来一样的，字就听它的；和另一遍对得上的，也听它的
fn sharpen(scan: &Scan) -> Scan {
    let mut scan = scan.clone();
    for c in &scan.close {
        let own = numbers(&plain(&c.text));
        // 说的是同一行，而且数字一样
        let here = |s: &Scrap| s.area.row_overlap(c.area) > 0.6 && s.area.right().min(c.area.right()) - s.area.x.max(c.area.x) > s.area.w.max(c.area.w) * 0.8;
        let agrees = |s: &Scrap| here(s) && numbers(&plain(&s.text)) == own;
        if let Some(k) = scan.han.iter().position(here) && (agrees(&scan.han[k]) || scan.latin.iter().any(agrees)) { scan.han[k].text.clone_from(&c.text); }
    }
    scan
}

fn merge(scan: &Scan) -> Vec<(Area, [String; 2])> {
    let mut groups: Vec<(Area, [Vec<&Scrap>; 2])> = scan.han.iter().map(|s| (s.area, [vec![s], vec![]])).collect();
    for s in &scan.latin {
        let hits: Vec<usize> = (0..groups.len()).filter(|k| groups[*k].0.row_overlap(s.area) > 0.5 && groups[*k].0.column_overlap(s.area) > 0.5).collect();
        let Some((&first, rest)) = hits.split_first() else {
            groups.push((s.area, [vec![], vec![s]]));
            continue;
        };
        groups[first].1[1].push(s);
        groups[first].0 = groups[first].0.union(s.area);
        for k in rest.iter().rev() {
            let (area, [han, latin]) = groups.remove(*k);
            let to = &mut groups[first];
            to.0 = to.0.union(area);
            to.1[0].extend(han);
            to.1[1].extend(latin);
        }
    }
    let text = |mut list: Vec<&Scrap>| {
        list.sort_by(|a, b| a.area.x.total_cmp(&b.area.x));
        list.iter().map(|s| &*s.text).collect::<Vec<_>>().join(" ")
    };
    let mut out: Vec<_> = groups.into_iter().map(|(area, both)| (area, both.map(text))).collect();
    out.sort_by(|a, b| a.0.y.total_cmp(&b.0.y).then(a.0.x.total_cmp(&b.0.x)));
    out
}

/// 一句话折成两三行的，接回一句。只接确实没说完的，表格和菜单里一行一行的不动
fn unwrap(list: Vec<(Area, [String; 2])>) -> Vec<(Area, [String; 2])> {
    struct Line {
        area: Area,
        texts: [String; 2],
        last: Area,
        count: usize,
    }
    let usual = middle(list.iter().map(|l| l.0.h).collect());
    let mut lines: Vec<Line> = list.into_iter().map(|(area, texts)| Line { area, texts, last: area, count: 1 }).collect();
    let mut i = 0;
    while i < lines.len() {
        let (up, h) = (lines[i].last, lines[i].last.h.min(usual * 1.3));
        // 正下方最近的一行
        let under = |k: &usize| {
            let b = lines[*k].area;
            let away = b.y - up.bottom();
            *k != i && lines[*k].count == 1 && away < h.min(b.h * 1.2) * 0.9 && away > -h * 0.4 && b.y > up.y + h * 0.5
                && ((b.x - up.x).abs() < h * 0.7 || (b.x + b.w / 2. - up.x - up.w / 2.).abs() < h * 0.7)
                && b.h.max(up.h) < b.h.min(up.h) * 1.65
        };
        let below = least((0..lines.len()).filter(under), |k| lines[*k].area.y);
        let Some(k) = below.filter(|k| lines[i].count < 5 && follows(pick(&lines[i].texts), pick(&lines[*k].texts), up, lines[*k].area)) else {
            i += 1;
            continue;
        };
        let low = lines.remove(k);
        if k < i { i -= 1; }
        let line = &mut lines[i];
        for (a, b) in line.texts.iter_mut().zip(low.texts) {
            if !a.is_empty() && !b.is_empty() && !(a.ends_with(is_han) && b.starts_with(is_han)) { a.push(' '); }
            a.push_str(&b);
        }
        (line.area, line.last, line.count) = (line.area.union(low.area), low.area, line.count + 1);
    }
    lines.into_iter().map(|l| (l.area, l.texts)).collect()
}

fn follows(a: &str, b: &str, up: Area, low: Area) -> bool {
    let (x, y) = (plain(a), plain(b));
    let Some(first) = y.split(' ').find(|w| !w.is_empty()) else { return false };
    if ENDED.hits(&x) { return false; }
    let han = a.chars().filter(|c| is_han(*c)).count();
    // 中文日文写满一行就折，下一行不会比上一行长
    if a.ends_with(is_han) || han > 8 { return han >= 12 && b.contains(is_han) && up.right() >= low.right() - low.h * 1.6; }
    // 下一行开头那个词要是放得下，就不是折行
    let room = (count(first) + 1) as f64 * low.w / count(&y).max(1) as f64 * 1.15;
    if up.w + room < low.w { return false; }
    let words = x.split(' ').filter(|w| !w.is_empty()).count();
    // 大写开头的可能是另起一句，前面那行够长才接
    words >= 3 && DATEHEAD.hits(&x) && DATETAIL.hits(&y) || words >= 4 && UNFINISHED.hits(&x) || words >= 5 && BEGINS.hits(&y) && !b.starts_with(char::is_uppercase) || words >= 12
}
