//! 取图的时候，对方的网站看得到要的是哪张图、什么时候、从哪个网络来的。图的地址里没有只属于你的编号，它就对不上是谁。
use super::text::bits;
use super::web::{Url, decode};

/// 去掉编号以后，谁来取都一样的地址。不敢说一样的，返回空，用户点了才取。mute 是没写大小、没有说明、点了也没用的图
pub fn common(url: &Url, mute: bool) -> Option<Url> {
    let host = url.host().to_lowercase();
    let shelf = shelf(&host).or_else(|| shelf(host.split_once('.').map_or("", |(_, h)| h)));
    // Google 本来就知道你看了哪封信。替别人中转的不算，那边看得到
    if shelf == Some(Shelf::Google) && !url.as_str().contains("proxy") { return Some(url.clone()); }
    let parts = parts(url);
    let last = parts.last().map_or("", String::as_str);
    let all: Vec<&str> = url.query().unwrap_or("").split('&').filter(|q| !q.is_empty()).collect();
    let (mut kept, mut picture) = (vec![], shelf.is_some() || file(last));
    for q in &all {
        let read = |s: &str| decode(s).unwrap_or_else(|| "?".into()).to_lowercase();
        let (name, value) = q.split_once('=').map_or((read(q), None), |(a, b)| (read(a), Some(read(b))));
        let verdict = match &value { None => bare(&name), Some(v) => judge(&name, v) };
        match verdict {
            Verdict::Keep => {
                kept.push(*q);
                picture |= value.is_some_and(|v| has(FORMATS, &name) && ["auto", "format", "png", "jpg", "jpeg", "gif", "webp"].iter().any(|k| v.contains(k)));
            }
            Verdict::Drop => {}
            // 说不准是编号，还是二维码的内容。去掉再取，取回来的可能是另一张图。图床上的 s 是头像多大；只有是和否的，带不出编号
            Verdict::Unsure => {
                let v = value.as_deref().unwrap_or(&name);
                if !(shelf == Some(Shelf::Coded) && name == "s" && mild(v) || ["true", "false"].contains(&v) && name.chars().count() <= 16 && name.chars().all(char::is_alphabetic)) { return None; }
                kept.push(q);
            }
        }
    }
    if !picture || parts.iter().any(|p| address(p)) || shelf != Some(Shelf::Coded) && parts.iter().any(|p| long(p)) { return None; }
    if shelf.is_none() {
        let watching = has(WATCHERS, host.split('.').next().unwrap_or("")) && parts.iter().any(|p| p.chars().count() >= 16 && p.contains(char::is_numeric));
        let odd = watching
            || host.split('.').any(|h| weight(h) >= 32 && !h.starts_with("pub-"))
            || parts.iter().any(|p| p.contains('=') && !settings(p))
            || says(&parts) && (mute || parts.iter().any(|p| p.contains(char::is_numeric)))
            || mute && blank(&parts) && last.to_lowercase().ends_with(".gif");
        if odd { return None; }
    }
    if kept.len() == all.len() && url.fragment().is_none() { return Some(url.clone()); }
    url.keeping(&kept)
}

/// 是来记“打开了”的，不是给人看的。tiny 是小得看不见的；大小说不准的，要网址自己这么说，又不像一张有名字的图。told 是写了说明的，只要是图片文件就不算
pub fn spies(url: &Url, tiny: bool, told: bool) -> bool {
    let parts = parts(url);
    let last = parts.last().map_or("", String::as_str);
    says(&parts) && (tiny || !(if told { file(last) } else { named(last) })) || tiny && (parts.iter().any(|p| ["o", "oo", "mo", "t"].contains(&p.to_lowercase().as_str())) || common(url, false).is_none() || blank(&parts))
}

fn has(list: &str, word: &str) -> bool { !word.is_empty() && list.split(' ').any(|w| w == word) }

// MARK: 参数

enum Verdict {
    Keep,
    Drop,
    Unsure,
}

/// 管大小和格式的，值也得像大小和格式才留着；版本、时间、活动编号，去掉也还是同一张图
fn judge(name: &str, value: &str) -> Verdict {
    let keep = |ok| if ok { Verdict::Keep } else { Verdict::Unsure };
    if has(LOOKS, name) || has(FORMATS, name) && value.contains(char::is_alphabetic) { return keep(mild(value)); }
    if has(STAMPS, name) { return if value.is_empty() || stamp(value) { Verdict::Drop } else { Verdict::Unsure }; }
    if name.starts_with("utm_") || ["ixid", "ixlib"].contains(&name) { return Verdict::Drop; }
    // Drupal 给每种尺寸算的校验码，人人一样，少了它有的网站不给图
    if name == "itok" { return keep(value.chars().count() <= 8); }
    if name != "name" { Verdict::Unsure } else if file(value) { Verdict::Drop } else { keep(mild(value)) }
}
fn bare(s: &str) -> Verdict { if stamp(s) { Verdict::Drop } else if mild(s) { Verdict::Keep } else { Verdict::Unsure } }

/// 路径里也有这么写的：/width=600,format=auto/
fn settings(part: &str) -> bool { part.to_lowercase().split(',').filter(|p| !p.is_empty()).all(|p| p.split_once('=').is_some_and(|(k, v)| !k.is_empty() && !v.is_empty() && matches!(judge(k, v), Verdict::Keep))) }

const LOOKS: &str = "w h width height wid hei imwidth maxwidth max-w max-h q quality qlt dpr scale size sz fit fill crop fp-x fp-y gravity mode rect ar upscale resize strip sharp zoom thumb ssl alt raw dl fl cs codec frame im_w onerror x-oss-process";
const FORMATS: &str = "auto fm format fmt f tp wx_fmt ext type content-type";
const STAMPS: &str = "v ver version rev t ts timestamp _ cb cache cachebuster nocache r rand random updated modified mtime hash";
const TERMS: &str = "auto small medium large orig original thumb thumbnail full big normal square fit lfit mfit fill crop cover contain clip scale max min pad fixed bounds inside outside limit down resize width height quality smart center middle top bottom left right face faces entropy edges focus focalpoint png jpg jpeg pjpg gif webp avif heic svg format compress mozjpeg progressive interlace lossless srgb tinysrgb true false all none media image imageview imagemogr imageslim strip orient sharp redirect px";

/// 每一截都是不超过四位的数，或者说大小、格式的词。这样编不出一个人来
fn mild(value: &str) -> bool {
    bits(value).count() <= 16
        && value.chars().all(|c| super::text::is_word(c) || ",.:-_*/|~+()!> ".contains(c))
        && bits(value).all(|bit| {
            let mut numbers = bit.split(|c: char| !c.is_numeric()).filter(|n| !n.is_empty());
            numbers.clone().count() < 3 && numbers.all(|n| n.chars().count() <= 4) && bit.split(char::is_numeric).filter(|w| !w.is_empty()).all(|w| w.chars().count() == 1 || has(TERMS, w))
        })
}

/// 时间、版本号，或者文件内容的校验码
fn stamp(s: &str) -> bool { s.contains(char::is_numeric) && s.chars().all(|c| c.is_ascii_hexdigit() || ".-_:tz".contains(c)) }

// MARK: 网站和路径

/// 专门放图的网站，网址里不写格式。Coded 的那一长串由网站自己编，是图的编号，不是人的
#[derive(Clone, Copy, PartialEq)]
enum Shelf {
    Google,
    Coded,
    Plain,
}
fn shelf(host: &str) -> Option<Shelf> {
    match host {
        "googleusercontent.com" | "ggpht.com" | "ytimg.com" => Some(Shelf::Google),
        "githubusercontent.com" | "qpic.cn" | "qlogo.cn" | "alicdn.com" | "images.unsplash.com" | "files.stripe.com" => Some(Shelf::Coded),
        "filekitcdn.com" | "static.licdn.com" | "scdn.co" | "slack-edge.com" => Some(Shelf::Plain),
        _ => None,
    }
}
/// 网站名第一截就是这些的，是专门来记谁点了、谁看了的。那里的图带着编号，就当是给每个人单独编的
const WATCHERS: &str = "track tracking trk click clicks open opens pixel beacon stats analytics metrics collect log logs";
const KINDS: &str = "png jpg jpeg gif webp heic avif svg";

/// 有人把网址转写两遍，邮箱地址里的 @ 就成了 %2540
fn parts(url: &Url) -> Vec<String> {
    url.path().split('/').filter(|p| !p.is_empty()).map(|p| { let once = decode(p).unwrap_or_else(|| p.into()); decode(&once).unwrap_or(once) }).collect()
}

/// 名字写着是一张图片，后面最多再跟一点尺寸：photo.jpg!small
fn file(name: &str) -> bool {
    let name = name.to_lowercase();
    let marks = "!@:_-~,.";
    KINDS.split(' ').any(|k| {
        let Some(i) = name.rfind(&format!(".{k}")) else { return false };
        let rest = &name[i + 1 + k.len()..];
        rest.is_empty() || rest.chars().count() <= 24 && rest.starts_with(|c| marks.contains(c)) && rest.chars().all(|c| super::text::is_word(c) || marks.contains(c)) && rest.split(|c: char| !c.is_numeric()).all(|n| n.chars().count() <= 4)
    })
}

/// 名字里的词，编号不算：open-9f8e7d6c-abcd.gif 只有 open 一个
fn words(part: &str) -> Vec<String> {
    let low = part.to_lowercase();
    let stem = low.split('.').next().unwrap_or("");
    let numbered = bits(stem).any(|b| b.contains(char::is_numeric));
    bits(stem)
        .filter_map(|bit| {
            let mut runs = bit.split(char::is_numeric).filter(|r| !r.is_empty());
            let first = runs.next()?;
            (runs.next().is_none() && !(numbered && bit.chars().all(|c| c.is_ascii_hexdigit()))).then(|| first.to_owned())
        })
        .collect()
}

/// 有一截只写着“打开”“像素”这一类的话：/open/、track-open、email_open_log.php，eo 是 email open。open-source 不算
fn says(parts: &[String]) -> bool { parts.iter().any(|p| { let w = words(p); w.iter().any(|w| has(TELLTALES, w)) && w.iter().all(|w| has(TELLTALES, w) || has(FILLERS, w)) }) }
const TELLTALES: &str = "open opens opened eo track tracker tracking trk pixel pixels beacon beacons seen imp impression";
const FILLERS: &str = "email mail log pic img image count web aws e t o x";

fn stem(s: &str) -> &str { s.split('.').next().unwrap_or("") }

/// 是一张有名字的图：hero.png。open/4711.gif、pixel.gif 没有名字
fn named(last: &str) -> bool { file(last) && !coded(stem(last), 16) && words(last).iter().any(|w| w.chars().count() > 3 && !has(TELLTALES, w)) }

/// 名字整个就是一串编号，没有一个人写的词；或者名字只有一两个字母，编号在上一层
fn blank(parts: &[String]) -> bool {
    let stem = stem(parts.last().map_or("", String::as_str));
    if stem.chars().count() < 3 { parts.iter().any(|p| coded(p, 16)) } else { coded(stem, 16) && !stem.split(['-', '_']).any(|w| w.chars().count() > 1 && w.chars().all(char::is_lowercase)) }
}

/// 给每个人单独编的，要装下很多东西，都特别长。二三十个、四十个字母的，多半只是图自己的编号
fn long(part: &str) -> bool { part.chars().count() >= 50 && (weight(part) >= 64 || bits(part).any(|b| coded(b, 21))) }

/// 像编号的字有多少个：十六进制的几截加起来，或者连成一长串的
fn weight(s: &str) -> usize { bits(s).map(|b| (b.chars().count(), b)).filter(|(n, b)| *n > 32 || b.chars().all(|c| c.is_ascii_hexdigit())).map(|(n, _)| n).sum() }

/// 大小写和数字混在一起，不像人写的
fn coded(part: &str, least: usize) -> bool {
    let (mut n, mut upper, mut lower) = (0, 0, 0);
    for b in part.bytes().filter(u8::is_ascii_alphanumeric) {
        n += 1;
        upper += b.is_ascii_uppercase() as usize;
        lower += b.is_ascii_lowercase() as usize;
    }
    n >= least && n - upper - lower > 1 && upper.min(lower) > 2 && upper * 4 >= lower && lower * 4 >= upper
}

/// 直接写着一个邮箱地址。icon@2x.png、pkg@1.2.3 不是
fn address(part: &str) -> bool {
    let Some((name, site)) = part.split_once('@') else { return false };
    !name.is_empty() && site.to_lowercase().split('.').filter(|s| !s.is_empty()).skip(1).any(|s| { let end = &s[..s.find(|c: char| !c.is_alphabetic()).unwrap_or(s.len())]; end.chars().count() > 1 && !has(KINDS, end) })
}
