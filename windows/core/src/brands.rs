use std::ops::Range;

/// 常见服务：名字、颜色、图标、官网的订阅管理页。随程序打包，不联网下载。
#[derive(PartialEq, Eq, Debug)]
pub struct Brand {
    pub key: &'static str,
    pub title: &'static str,
    pub color: u32,
    /// 识别名字用的小写别名
    pub names: &'static [&'static str],
    /// 24×24 的 SVG 路径；没有的显示首字母
    pub path: Option<&'static str>,
    pub manage: Option<&'static str>,
    /// 官网以外，它发邮件用的域名
    pub mail: &'static [&'static str],
}

pub static ALL: &[Brand] = include!(concat!(env!("OUT_DIR"), "/brands.rs"));

pub fn get(key: &str) -> Option<&'static Brand> { ALL.iter().find(|b| b.key == key) }

/// 名字里提到了哪个服务，写得最长的优先：“YouTube Music” 不会认成 YouTube。
/// 前后不能紧挨着别的字母，避免 “notion” 命中 “promotion”。
pub fn find(text: &str) -> Option<(&'static Brand, Range<usize>)> {
    let lower = |c: char| Some(c.to_lowercase()).filter(|l| l.len() == 1).and_then(|mut l| l.next()).unwrap_or(c);
    let mut chars: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, lower(c))).collect();
    // 带着单独重音符号的，不算普通字母
    for i in 1..chars.len() { if ('\u{300}'..='\u{36F}').contains(&chars[i].1) { chars[i - 1].1 = '\u{FFFD}'; } }
    let joins = |a: Option<char>, b: Option<char>| a.zip(b).is_some_and(|(a, b)| a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric());
    let (mut best, mut longest) = (None, 0);
    for brand in ALL {
        for name in brand.names {
            let want: Vec<char> = name.chars().collect();
            if want.len() <= longest || want.len() > chars.len() { continue; }
            let hit = (0..=chars.len() - want.len()).find(|&i| {
                let end = i + want.len();
                chars[i..end].iter().map(|c| c.1).eq(want.iter().copied())
                    && !joins(i.checked_sub(1).map(|k| chars[k].1), want.first().copied())
                    && !joins(chars.get(end).map(|c| c.1), want.last().copied())
            });
            if let Some(i) = hit {
                best = Some((brand, chars[i].0..chars.get(i + want.len()).map_or(text.len(), |c| c.0)));
                longest = want.len();
            }
        }
    }
    best
}

pub fn matching(name: &str) -> Option<&'static Brand> { find(name).map(|(b, _)| b) }
