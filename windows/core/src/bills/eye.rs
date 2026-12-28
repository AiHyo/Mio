//! Windows 自带的识别看一遍常有认错的，尤其是数字。同一张图用不同的放大办法多看几遍，逐字投票合成一页。
//! 拉宽了数字认得准，汉字会散架，所以文字只听没拉宽的几遍，数字听全部
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::LazyLock;

use super::scan::{Area, Scan, Scrap};
use super::{least, most};
use crate::icu::{Pattern, numeric};

/// 看一遍的结果，一行一行的词
#[derive(Clone, Debug, Default)]
pub struct Look {
    /// 没有拉宽
    pub plain: bool,
    pub lines: Vec<Vec<Scrap>>,
}

const DEEP: &str = "$()[]{}|/@,;Q\\";
const LOW: &str = "gjpqy";
const TALL: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789bdfhkltß%&#?!äöü";

fn han(c: char) -> bool { ('\u{2E81}'..'\u{A000}').contains(&c) }
fn digit(c: char) -> bool { c.is_ascii_digit() }

/// 框是贴着笔画的。按这个词用到的字母，从框的高度推出字号；推不出的给空
fn size(w: &Scrap) -> Option<f64> {
    let (t, h) = (&*w.text, w.area.h);
    if t.contains(han) { return (!"一二丨亻冫丿".contains(t)).then_some(h / 0.96); }
    if t.contains(|c| DEEP.contains(c)) { return None; }
    let (tall, low) = (t.contains(|c| TALL.contains(c)), t.contains(|c| LOW.contains(c)));
    (tall || low || t.contains(char::is_alphabetic)).then_some(h / if tall && low { 0.97 } else if tall { 0.75 } else if low { 0.76 } else { 0.55 })
}
fn em(words: &[Scrap]) -> f64 {
    let mut all: Vec<f64> = words.iter().filter_map(size).collect();
    all.sort_by(f64::total_cmp);
    if all.is_empty() { words.iter().map(|w| w.area.h).fold(1., f64::max) / 0.9 } else { all[all.len() / 2] }
}
/// 补成一整行那么高，和 Mac 认出来的框一样：后面的规则要靠它看字号和行距
fn whole(words: &[Scrap]) -> Area {
    let m = em(words);
    let mut feet: Vec<f64> = words
        .iter()
        .filter_map(|w| {
            let has = |set: &str| w.text.contains(|c| set.contains(c));
            if w.text.contains(han) { Some(w.area.bottom() - 0.1 * m) } else if has(LOW) || has(DEEP) { Some(w.area.bottom() - 0.21 * m) } else { has(TALL).then(|| w.area.bottom()) }
        })
        .collect();
    feet.sort_by(f64::total_cmp);
    let foot = feet.get(feet.len() / 2).copied().unwrap_or_else(|| words.iter().map(|w| w.area.bottom()).fold(f64::MIN, f64::max));
    let (x, right) = (words.iter().map(|w| w.area.x).fold(f64::MAX, f64::min), words.iter().map(|w| w.area.right()).fold(f64::MIN, f64::max));
    Area { x, y: foot - 1.025 * m, w: right - x, h: 1.33 * m }
}

/// 一行里隔得远的断开：表格的几栏会认成一行
fn split(look: &Look) -> Vec<Vec<Scrap>> {
    let mut out: Vec<Vec<Scrap>> = vec![];
    for line in &look.lines {
        let line: Vec<Scrap> = line.iter().filter(|w| w.area.w > 0. && w.area.h > 0.).cloned().collect();
        if line.is_empty() { continue; }
        let wide = em(&line) * 1.4;
        for w in line {
            match out.last_mut() {
                Some(part) if part.last().is_some_and(|l| w.area.x - l.area.right() <= wide) => part.push(w),
                _ => out.push(vec![w]),
            }
        }
        out.push(vec![]);
    }
    out.retain(|p| !p.is_empty());
    out
}

/// 把一行里挨着的几个词接起来：数字中间的空隙按字心的距离算，别的按空白算。隔得像是丢了一个字的，写成 ?
fn join(words: &[Scrap], right: f64) -> String {
    let m = em(words);
    let thin = |c: char| if c == '1' { 0.1 } else { 0.23 };
    let sign = |c: char| "．，.,·、:：/-一—".contains(c);
    let mut blanks: Vec<f64> = words.windows(2).map(|w| (w[1].area.x - w[0].area.right()) / m).filter(|g| *g > 0.12).collect();
    blanks.sort_by(f64::total_cmp);
    // 别的词都挨得紧，偏偏数字旁边空出一大块，也是丢了一个字
    let hollow = |gap: f64| blanks.len() > 3 && blanks[blanks.len() / 2] < 0.36 && gap > 0.62 && gap < 1.35;
    let mut s = words[0].text.clone();
    for pair in words.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let (Some(x), Some(y)) = (a.text.chars().last(), b.text.chars().next()) else { continue };
        let gap = (b.area.x - a.area.right()) / m;
        let counted = s.chars().rev().nth(1).is_some_and(digit);
        let near = if digit(x) && digit(y) {
            let apart = gap + thin(x) + thin(y);
            if apart > 1.05 && apart < 2.3 {
                s = s + "?" + &b.text;
                continue;
            }
            apart < 0.7
        } else if ".,．，".contains(x) && counted && gap > 0.7 && gap < 2.3 {
            s = s + "? " + &b.text;
            continue;
        } else if digit(x) && sign(y) || digit(y) && sign(x) {
            gap < 0.3
        } else if han(x) && han(y) {
            gap < 0.6
        } else {
            gap < if han(x) || han(y) { 0.25 } else { 0.15 }
        };
        if !near { s.push(' '); }
        if x.is_alphabetic() && digit(y) && hollow(gap) { s.push('?'); }
        if digit(x) && y.is_alphabetic() && hollow(gap) { s.insert(s.len() - 1, '?'); }
        s.push_str(&b.text);
    }
    let end = words[words.len() - 1].area.right();
    if s.ends_with(['.', ',', '．', '，']) && s.chars().rev().nth(1).is_some_and(digit) && right - end > 0.7 * m { s.push('?'); }
    s
}

// 常认错的写法

/// 一个字拆成了两半的
const BROKEN: &[(&str, &str)] = &[
    ("纟卖", "续"), ("至刂", "到"), ("贝长", "账"), ("亻寸", "付"), ("扌口", "扣"), ("扌囗", "扣"), ("扌只", "扣"), ("冫欠", "次"), ("氵欠", "次"), ("讠十", "计"), ("讠丁", "订"), ("讠了", "订"), ("日寸", "时"), ("氵肖", "消"), ("亻乍", "作"),
    ("亻介", "价"), ("亻直", "值"), ("礻见", "视"), ("钅占", "钻"), ("阝章", "障"), ("扌寺", "持"), ("阝艮", "限"), ("木又", "权"), ("禾只", "积"), ("禾口", "和"), ("亻呆", "保"), ("亻尔", "你"), ("扌是", "提"), ("扌安", "按"), ("讠羊", "详"),
    ("讠青", "请"), ("忄青", "情"), ("贝勾", "购"), ("贝占", "贴"), ("纟充", "统"), ("纟及", "级"), ("1也", "地"), ("力口", "加"), ("女口", "如"), ("氵舌", "活"), ("讠兑", "说"), ("言周", "调"), ("木示", "标"), ("木几", "机"), ("扌丁", "打"),
    ("扌妾", "接"), ("讠午", "许"), ("亻言", "信"), ("彳寸", "付"), ("衤卜", "补"),
];
/// 按顺序一条一条换过去
static REPAIRS: LazyLock<Vec<(Pattern, &str)>> = LazyLock::new(|| {
    let list: &[(&str, &str)] = &[
        // 中文、日文里认惯了错的几个字
        (r"(?<=[续扣月年季])[些苤苎弗]", "费"),
        ("目动", "自动"),
        ("纟 ?丁", "续订"),
        (r"自 ?动? ?[卖续] ?费|自 ?[动卖续]? ?[些苤]", "自动续费"),
        (r"续 (?=记录|管理|日期|时间|金额|周期|价格|方式|服务|$)", "续费"),
        (r"有[^\d\w]{0,3}(?:效期|效|期)?[^\d\w]{0,3}至(?=\W{0,2}20\d\d)", "有效期至"),
        (r"(?<=\d) ?田(?=小?請求)", "円"),
        (r"(?<=\d) ?田(?=$|[^\w])", "円"),
        (r"(?<=円)小(?=請求)", "が"),
        (r"税[达迅迄迂](?=$|\W)", "税込"),
        (r"(?<=\d日)[仁长](?=[^\W\d])", "に"),
        (r"(?<=\d日)力[、,]?犭?", "から"),
        (r"(?:次|:?欠|乬) ?回 ?(?:訁吾|訁|言)?請? ?求日", "次回請求日"),
        (r"解約手[統続][^\d]{0,4}完了", "解約完了"),
        (r"驗(?=期間|終了)", "験"),
        (r"(?<![^\s¥])乙(?=\d{3}(?!\d))", "2,"),
        // 符号
        (r"(?<=\d)[一—](?=\d{1,2}月)", "-"),
        (r"(?<=[A-Za-z\d]) ?[一—] ?(?=[A-Z])", " – "),
        (r"[一—] ?(?=[$¥€£₺])", "-"),
        (r"(?<!\w)[乇衫](?=\d)", "₺"),
        (r"(?<!\w)[乏飞毛专《€](?=\d+[.,]\d\d)", "€"),
        (r"(?<=, 20\d\d) (?=\d{1,2} [a-z])", ", "),
        (r"(?<=\d)[^\x00-\xff年月日号天个元第至到共](?=\d{1,2}[/.-])", "?"),
        (r"(?<=[a-z])Com(?![a-z])", ".com"),
        (r"(?<=\d) ?(?:礼|几|丌)(?!\w)", " TL"),
        (r"IJ(?=[a-zA-Z])", "U"),
        (r"(?<=[A-Z])LJ(?=[A-Z]|\b)", "U"),
        (r"\bV[l1I|i][sS]a\b", "Visa"),
        (r"\bAra[l1I|i]{2}k\b", "Aralık"),
        (r"\bKa[sS][l1I|]?m\b", "Kasım"),
        (r"(?<=\d) ?/ ?[Yy][Il1|ıi]{2}(?!\w)", " / yıl"),
        (r"\bTo ?(?:ta)?[《饴]1?(?!\w)|^To ?(?:ta)?[^\x00-\xff][1丨l|]?$", "Total"),
        (r"(?<=[€$£] )引(?= )", "al"),
        (r"(?<=\bal )a[^\s\d]o\b", "año"),
        (r"(?<=[a-z])[•·](?=[A-Z][a-z])", "-"),
        (r"(?<!\w)[丨l|](?=ptal)", "İ"),
        (r"(?<=[a-zıüöşç])乙(?!\w)", "z"),
        (r"(?<=\d) _ (?=[A-Z\d])", " – "),
        (r"\bTO(?=[a-z])", "To"),
        (r"\$(?=ubat)", "Ş"),
        (r"(?<![A-Za-z\d])S(?=\d{1,5}(?:[.,]\d\d)?(?: ?/| per | a ))", "$"),
        // 数字
        (r"(?<=(?<!\d)20\d\d)[.,](?=[01]?\d[.,][0-3]?\d(?!\d))", "."),
        (r"(?<=(?<!\d)20\d\d\.[01]?\d)[.,](?=[0-3]?\d(?!\d))", "."),
        (r"(?<=\d) ?[·・。、》] ?(?=\d)", "."),
        (r"(?<=\d) ?[一—–~] ?(?=\d)", "-"),
        (r"(?<=/\d)&(?=\d{4})", "8/"),
        (r"(?<=\d) ?& ?(?=\d\d(?!\d))", "8."),
        (r"(?<=\d)&(?!\w)", "8."),
        (r"(?<=/\d) ?z(?=\d{4})", "2/"),
        (r"(?<=\d)[Cc][0Oo](?![\da-zA-Z])", ".00"),
        (r"(?<=\d)[CcmQ](?=\d)", ".0"),
        (r"(?<=\d)囤(?=0)", ",0"),
        (r"(?<=\d)[佣開开闐圓](?!\w)", "00"),
        (r"(?<=\d[.,])(?:[Oo0]{2}|[佣開开闐圓們]|冂0)(?![\da-zA-Z])", "00"),
        (r"(?<=\d)[生在](?= ?\d)", "4,"),
        (r"(?<=\d)[乙艺](?= ?\d)", "2,"),
        (r"(?<=\d)孔(?= ?\d)", "7,"),
        (r"弘(?!\w)", "34"),
        (r"(?<=[ 年月])[\]|lI丨](?= ?\d?\d?[年月日])", "1"),
        (r"(?<=\d)[\]|lI丨](?=[\d月日.,/-]|$)", "1"),
        (r"(?<![\w.])[\]|lI丨](?=\d{0,9}[.,/-]\d)", "1"),
        (r"(?<=[1-3]) (?=\d ?[月日])", ""),
        (r"(?<=\d) (?=[年月日])", ""),
        (r"(?<=[年月]) (?=\d)", ""),
        (r"(?:IJ|U|lJ|1J|\|J)[S5] ?[D0](?![a-z])", "USD"),
        (r"(?:IJ|U|lJ|1J|\|J)S(?=[$S¥])", "US"),
        (r"(?<=US)S(?=\d)", "$"),
        (r"(?<![A-Za-z\d])S(?=\d{1,9}[.,]\d\d(?!\d))", "$"),
        (r"(?<![A-Za-z\d])[YV](?=\d{1,9}[.,]\d\d(?!\d))", "¥"),
        (r"(?<![A-Za-z\d])C(?=\d{1,4}[.,]\d\d(?!\d))", "€"),
        (r"(?<=[$¥£]) (?=[\dIlO|])", ""),
        (r"(?<=[$¥£])[Il|\]](?=[\dO.,])", "1"),
        (r"(?<=[$¥£]1)[OQ]", "0"),
        (r"(?<=\d) ?[乏飞£毛专《€](?![\d\w])", " €"),
        (r"([$¥€£₺])(?=\1)", ""),
        // 字母
        (r"(?<=[A-Za-z])I(?=[a-zI]{0,20}[a-z])", "l"),
        (r"(?<=[a-z])I(?=[A-Zl]|\b)", "l"),
        (r"(?<=[a-z])[|丨](?![|丨])", "l"),
        (r"\\/(?=[a-z])", "V"),
        (r"(?<=[a-z])O(?=[a-zl])", "o"),
        (r"(?<=[a-z])0(?![\d.])", "o"),
        (r"\b0n\b", "on"),
        (r"凵(?=[a-zA-Z])", "LI"),
        (r"(?<![A-Za-z\d])l(?=[bcdfghjkmnpqrstvwxz][a-z])", "I"),
        (r"(?<![A-Za-z\d])l(?=[A-Z])", "I"),
        (r"(?<![A-Za-z\d.])0(?=[a-z]{2})", "O"),
        (r"(?<![A-Za-z\d.])1(?=[a-z]{4})", "I"),
        (r"\btO\b", "to"),
        (r"\bOf\b", "of"),
        (r"\byenne\b", "yerine"),
        (r" {2,}", " "),
    ];
    list.iter().map(|(p, to)| (Pattern::new(p), *to)).collect()
});
/// 规则要看的词里，带 i、l 的常常混着认
const LOOKALIKES: &str = "invoice billing billed bill bills subscription subscriptions renewal will annually annual monthly yearly quarterly weekly trial expires expired until total subtotal price including included period plan plans active cancelled canceled client service services license membership family limit limited yillik aylik yili tarihi tarihinde iptal iptali yenilenir yenilenecek itibaren prelevement facturation resiliation mensile annuale abbonamento mensual anual siguiente cliente jahrlich monatlich verlangerung kundigung falligkeit zahlung";
static SPELLINGS: LazyLock<BTreeMap<String, &str>> = LazyLock::new(|| LOOKALIKES.split(' ').map(|w| (blur(w), w)).collect());
/// 长一些的词，差一个字母也认得出
const LONG: &str = "january february september october november december renews renewal subscription janvier février septembre octobre novembre décembre januar februar oktober dezember enero febrero septiembre octubre noviembre diciembre gennaio febbraio settembre ottobre novembre dicembre janeiro fevereiro setembro outubro novembro dezembro haziran temmuz ağustos";
static LETTERS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(?<!\w)(?:\p{Latin}|\|)(?:\p{Latin}|[01|!]){3,}(?!\w)"));

fn bare(c: char) -> char {
    match c {
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'à' | 'â' | 'ä' | 'á' => 'a',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c.to_ascii_lowercase(),
    }
}
/// 长得像的字母都写成一样的
fn blur(w: &str) -> String {
    w.chars().map(|c| match bare(c) {
        'l' | '1' | '|' | '!' | 'ı' => 'i',
        '0' => 'o',
        c => c,
    }).collect()
}

fn repair(s: &str) -> String {
    let narrow = |c| match c {
        '：' => ':', '，' => ',', '．' => '.', '（' => '(', '）' => ')', '％' => '%', '￥' => '¥', '／' => '/', '－' => '-', '＋' => '+', '＄' => '$', '｜' => '|', '；' => ';', '！' => '!', '？' => '?', '“' | '”' => '"', '‘' | '’' => '\'', c => c,
    };
    let mut s: String = s.replace('℃', if s.contains("℃om") { ".c" } else { "C" }).chars().map(narrow).collect();
    for (pair, to) in BROKEN {
        let mut c = pair.chars();
        let (a, b) = (c.next().unwrap(), c.next().unwrap());
        for gap in ["", " ", ".", "·"] { if s.contains(a) { s = s.replace(&format!("{a}{gap}{b}"), to); } }
    }
    for (p, to) in REPAIRS.iter() { for m in p.all(&s).iter().rev() { s.replace_range(m.start..m.end, to); } }
    for m in LETTERS.all(&s).iter().rev() {
        let w = &m.groups[0];
        let known = |r: &&str| w.chars().map(bare).eq(r.chars().map(bare));
        let off = |r: &&str| r.chars().count() == w.chars().count() && r.chars().zip(w.chars()).filter(|(a, b)| bare(*a) != bare(*b)).count() == 1;
        let long = || if w.len() < 6 || LONG.split(' ').any(|r| known(&r)) { None } else { LONG.split(' ').find(off) };
        let Some(right) = SPELLINGS.get(&blur(w)).copied().or_else(long).filter(|r| !known(r)) else { continue };
        // 开头的 I 多半是小写的 l 或 i 认错的，看不出大小写
        let first = right.chars().next().unwrap();
        let upper = w.starts_with(char::is_uppercase) && (!w.starts_with('I') || first == 'i');
        let word = if upper { first.to_uppercase().chain(right.chars().skip(1)).collect() } else { (*right).to_owned() };
        s.replace_range(m.start..m.end, &word);
    }
    s.trim().into()
}

// 投票

/// 几遍里说的是同一行、左右压着的，算一块。返回每块的位置
fn regions(looks: &[Vec<Vec<Scrap>>]) -> Vec<Area> {
    let across = |a: Area, b: Area| (a.right().min(b.right()) - a.x.max(b.x)).max(0.) > a.w.min(b.w) * 0.5;
    let mut groups: Vec<Vec<(usize, Area)>> = vec![];
    for (k, look) in looks.iter().enumerate() {
        for part in look {
            let area = whole(part);
            let (hits, rest): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| g.iter().any(|(_, c)| area.row_overlap(*c) > 0.5 && across(area, *c)));
            groups = rest;
            groups.push(hits.into_iter().flatten().chain([(k, area)]).collect());
        }
    }
    let mut out: Vec<Area> = vec![];
    for g in groups {
        let mut by: BTreeMap<usize, Vec<Area>> = BTreeMap::new();
        for (k, area) in g { by.entry(k).or_default().push(area); }
        let mut by: Vec<Vec<Area>> = by.into_values().collect();
        by.sort_by_key(Vec::len);
        let half = by.len() / 2;
        // 过半的遍数都把它断成了几段，才断
        if by[half].len() > 1 {
            let mut cut = std::mem::take(&mut by[half]);
            cut.sort_by(|a, b| a.x.total_cmp(&b.x));
            for area in cut {
                match out.last_mut() {
                    // 其实紧挨着：只是这一遍中间漏认了
                    Some(last) if area.row_overlap(*last) > 0.5 && (area.x - last.right()).abs() < area.h * 0.4 => *last = last.union(area),
                    _ => out.push(area),
                }
            }
            continue;
        }
        let each: Vec<Area> = by.iter().map(|v| v.iter().copied().reduce(Area::union).unwrap()).collect();
        let sorted = |f: fn(&Area) -> f64| {
            let mut v: Vec<f64> = each.iter().map(f).collect();
            v.sort_by(f64::total_cmp);
            v
        };
        // 有两遍伸得出去就算：行尾的 € 常常只有一两遍认得出
        let (lefts, rights) = (sorted(|a| a.x), sorted(|a| a.right()));
        let (x, right) = (lefts[1.min(lefts.len() - 1)], rights[rights.len().saturating_sub(2)]);
        out.push(Area { x, y: sorted(|a| a.y)[half], w: right - x, h: sorted(|a| a.h)[half] });
    }
    out
}

/// b 的每个字对到 a 的哪个字上。返回差多少，a 每一位对上的字（没有就空），和每个缝里多出来的字
fn align(a: &[char], b: &[char]) -> (f64, Vec<Option<char>>, Vec<String>) {
    const LOST: f64 = 0.8;
    let differ = |x: char, y: char| {
        if x == y {
            0.
        } else if x == '?' || y == '?' || x == ' ' && ".,".contains(y) || y == ' ' && ".,".contains(x) {
            0.3
        } else if x.eq_ignore_ascii_case(&y) {
            0.4
        } else if digit(x) == digit(y) {
            0.7
        } else {
            1.
        }
    };
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0.; m + 1]; n + 1];
    for i in 0..=n {
        for j in 0..=m {
            d[i][j] = match (i, j) {
                (0, _) => j as f64 * LOST,
                (_, 0) => i as f64 * LOST,
                _ => f64::min(d[i - 1][j - 1] + differ(a[i - 1], b[j - 1]), f64::min(d[i - 1][j], d[i][j - 1]) + LOST),
            };
        }
    }
    let (mut at, mut gaps) = (vec![None; n], vec![String::new(); n + 1]);
    let (mut i, mut j) = (n, m);
    while i + j > 0 {
        if i > 0 && j > 0 && (d[i][j] - d[i - 1][j - 1] - differ(a[i - 1], b[j - 1])).abs() < 1e-6 {
            (i, j) = (i - 1, j - 1);
            at[i] = Some(b[j]);
        } else if i > 0 && (d[i][j] - d[i - 1][j] - LOST).abs() < 1e-6 {
            i -= 1;
        } else {
            j -= 1;
            gaps[i].insert(0, b[j]);
        }
    }
    (d[n][m], at, gaps)
}

/// 逐字投票。认丢比认多常见，“没有”只算半票；带 ? 的那遍不知道是什么，不投
fn elect(reads: &[(bool, String)]) -> String {
    let reads: Vec<(bool, Vec<char>)> = reads.iter().filter(|r| !r.1.is_empty()).map(|r| (r.0, r.1.chars().collect())).collect();
    let mut words: Vec<&Vec<char>> = reads.iter().filter(|r| r.0).map(|r| &r.1).collect();
    let no_plain = words.is_empty();
    if no_plain { words = reads.iter().map(|r| &r.1).collect(); }
    // 主干用和别的几遍最像的那遍，尽量不要带 ? 的
    let Some(pivot) = least(words.iter(), |a| words.iter().map(|b| align(a, b).0).sum::<f64>() + a.iter().filter(|c| **c == '?').count() as f64 * 2.) else { return String::new() };
    let votes: Vec<_> = reads.iter().map(|(plain, r)| {
        let (_, at, gaps) = align(pivot, r);
        (*plain || no_plain, at, gaps)
    }).collect();
    let pick = |get: &dyn Fn(&[Option<char>], &[String]) -> String, here: String, number: bool| -> String {
        let mut counts: Vec<(String, f64)> = vec![];
        for (plain, at, gaps) in &votes {
            if !plain && !number { continue; }
            let v = get(at, gaps);
            if number && v == "?" { continue; }
            let weight = if !number { 1. } else if v.is_empty() { 0.5 } else if v == " " { 0.3 } else { 1. };
            match counts.iter_mut().find(|c| c.0 == v) {
                Some(c) => c.1 += weight,
                None => counts.push((v, weight)),
            }
        }
        most(counts, |c| c.1 + if c.0 == here { 0.01 } else { 0. }).map_or(here, |c| c.0)
    };
    let number = |i: usize| pivot.get(i).copied().is_some_and(digit);
    let mut out = String::new();
    for i in 0..=pivot.len() {
        let (before, after) = (i > 0 && number(i - 1), number(i));
        let sign = |k: usize, set: &str| pivot.get(k).is_some_and(|c| set.contains(*c));
        out += &pick(&|_, gaps| gaps[i].clone(), String::new(), before && after || before && sign(i, ".,/-") || after && i > 0 && sign(i - 1, ".,/-$¥€£"));
        let Some(&c) = pivot.get(i) else { break };
        let counted = digit(c) || "?.,/-:$¥£€".contains(c) && (before || number(i + 1)) || c == ' ' && before && number(i + 1);
        out += &pick(&|at, _| at[i].map_or(String::new(), Into::into), c.to_string(), counted);
    }
    out
}

const CURRENCY: &str = r"(?:TL|€|£|\$|¥|₺|EUR|USD|GBP|TRY|PLN|CZK|SEK|NOK|DKK|BRL|元|円)";
super::patterns! {
    /// 空着的那一格是丢了的逗号或小数点
    COMMA = format!(r"(?<=(?<![\d.,])\d{{1,3}}) (?=\d\d ?{CURRENCY})");
    POINT = r"(?<=[$¥€£₺]\d{1,4}) (?=\d\d(?!\d))";
    SLASH = r"(?<=(?<!\d)\d{1,2}/\d{1,2}) (?=20\d\d(?!\d))";
    /// 带洞的数
    HOLED = r"\d[\d.,:/ -]*\?[\d.,:/?-]*|\?[.,]?\d[\d.,:/-]*";
    NUMBER = r"\d(?:[\d.,:/ -]*\d)?";
    PRICE = r"(?<![\d.,/:-])\d[\d.,]*\d(?![\d:-]|/\d)";
    LEAD = format!("{CURRENCY}$");
    TRAIL = format!("^{CURRENCY}");
    SIGNED = r"([$¥€£₺]) ?(\d[\d.,]*\d|\d)|(\d[\d.,]*\d) ?(€|TL)";
    EURO = r"€\d";
}

fn replace(s: &str, p: &Pattern, to: impl Fn(&str, Range<usize>) -> String) -> String {
    let mut out = s.to_owned();
    for m in p.all(s).iter().rev() { out.replace_range(m.start..m.end, &to(s, m.start..m.end)); }
    out
}
fn digits(s: &str) -> Vec<&str> { s.split(|c: char| !digit(c)).filter(|n| !n.is_empty()).collect() }
fn holes(s: &str) -> String { s.chars().map(|c| if digit(c) { '?' } else { c }).collect() }

/// 补上逗号；带洞的数整个作废
fn mend(s: &str) -> String {
    let s = replace(s, &COMMA, |_, _| ",".into());
    let s = replace(&s, &POINT, |_, _| ".".into());
    let s = replace(&s, &SLASH, |_, _| "?".into());
    replace(&s, &HOLED, |s, r| holes(&s[r]))
}

/// 货币符号常常只有一两遍认得出：别的几遍是没认出来，不是认成了没有
fn signs(s: &str, reads: &[String]) -> String {
    let s = replace(s, &PRICE, |s, r| {
        let (own, left, right) = (&s[r.clone()], s[..r.start].trim_end(), s[r.end..].trim_start());
        if digits(own).len() < 2 || LEAD.hits(left) || TRAIL.hits(right) { return own.into(); }
        let mut seen: Vec<(bool, String, usize)> = vec![];
        for m in reads.iter().flat_map(|r| SIGNED.all(r)) {
            let (front, sign, number) = if m.groups[1].is_empty() { (false, &m.groups[4], &m.groups[3]) } else { (true, &m.groups[1], &m.groups[2]) };
            if digits(number) != digits(own) { continue; }
            match seen.iter_mut().find(|x| (x.0, &x.1) == (front, sign)) {
                Some(x) => x.2 += 1,
                None => seen.push((front, sign.clone(), 1)),
            }
        }
        match most(seen, |x| x.2 as f64 + if x.0 { 0. } else { 0.5 }) {
            Some((true, sign, _)) => format!("{sign}{own}"),
            Some((false, sign, _)) => format!("{own} {sign}"),
            None => own.into(),
        }
    });
    // 真的 £ 每遍都认得稳；有一遍认成 €，就是 €
    if s.contains('£') && !s.contains('€') && reads.iter().any(|r| EURO.hits(r)) { s.replace('£', "€") } else { s }
}

/// 几遍合成一页。没有两遍以上对得上的数字，在核对的那一份里抹掉，后面就只拿它给人选、不直接填
pub fn merge(looks: &[Look]) -> Scan {
    let parts: Vec<Vec<Vec<Scrap>>> = looks.iter().map(split).collect();
    let mut scan = Scan::default();
    for area in regions(&parts) {
        let reads: Vec<(bool, String)> = looks
            .iter()
            .zip(&parts)
            .map(|(look, parts)| {
                let mid = |w: &Scrap| w.area.x + w.area.w / 2.;
                let mut words: Vec<Scrap> = parts.iter().flatten().filter(|w| mid(w) > area.x - 2. && mid(w) < area.right() + 2. && w.area.row_overlap(area) > 0.5).cloned().collect();
                words.sort_by(|a, b| a.area.x.total_cmp(&b.area.x));
                (look.plain, if words.is_empty() { String::new() } else { repair(&join(&words, area.right())) })
            })
            .collect();
        let texts: Vec<String> = reads.iter().map(|r| r.1.clone()).collect();
        let text = signs(&mend(&repair(&elect(&reads))), &texts);
        if text.is_empty() { continue; }
        let known: Vec<String> = texts.iter().map(|t| mend(t)).collect();
        let check = replace(&text, &NUMBER, |s, r| {
            let own = digits(&s[r.clone()]);
            // 全角的数字核对不了，当没看清
            if s[r.clone()].contains(|c: char| c.is_numeric() && !c.is_ascii()) { return s[r].chars().map(|c| if c.is_numeric() { '?' } else { c }).collect(); }
            let times = known.iter().filter(|t| digits(t).windows(own.len()).any(|w| w == own)).count();
            if times >= 2 { s[r].into() } else { holes(&s[r]) }
        });
        scan.han.push(Scrap { text, area });
        scan.latin.push(Scrap { text: check, area });
    }
    scan
}

/// 这一页的字有多高，用来决定放大几倍
pub fn letter(look: &Look) -> Option<f64> {
    let mut all: Vec<f64> = look.lines.iter().flatten().filter(|w| w.text.contains(|c| han(c) || numeric(c) || c.is_alphabetic())).filter_map(size).collect();
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 3).copied()
}
