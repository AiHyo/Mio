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

/// 发件人的图标，只认邮箱地址的域名，名字谁都能乱写。几个服务共用一个域名时，才按名字分
pub fn sender(name: &str, address: &str) -> Option<&'static Brand> {
    let host = address.rsplit('@').next().unwrap_or("").to_lowercase();
    if is_personal(&host) { return None; }
    let site = base(&host);
    let label = site.split('.').next().unwrap_or("");
    let those: Vec<_> = ALL.iter().filter(|b| b.mail.contains(&site.as_str()) || b.manage.is_some_and(|m| base(m.split('/').filter(|p| !p.is_empty()).nth(1).unwrap_or("")) == site)).collect();
    if those.is_empty() { return None; }
    let named = matching(name);
    those.iter().copied().find(|b| Some(*b) == named).or_else(|| those.iter().copied().find(|b| b.names.contains(&label))).or(if those.len() == 1 { Some(those[0]) } else { None })
}

/// 谁都能注册的邮箱，说明不了是哪家公司
pub fn is_personal(host: &str) -> bool {
    let mut labels = host.split('.').filter(|l| !l.is_empty());
    let first = labels.next().unwrap_or("");
    // 后面几个是每个国家各有一个的：yahoo.co.jp、hotmail.fr
    MAILBOXES.split(' ').any(|m| m == host) || labels.clone().count() < 3 && ["hotmail", "outlook", "live", "yahoo", "gmx", "yandex"].contains(&first) && labels.all(|l| l.chars().count() < 4)
}
const MAILBOXES: &str = "gmail.com googlemail.com msn.com icloud.com me.com mac.com ymail.com rocketmail.com aol.com aim.com qq.com vip.qq.com foxmail.com 163.com vip.163.com 126.com vip.126.com yeah.net sina.com vip.sina.com sina.cn sohu.com 139.com 189.cn wo.cn 21cn.com tom.com aliyun.com proton.me protonmail.com pm.me tutanota.com tutamail.com tuta.com tuta.io hey.com fastmail.com fastmail.fm zoho.com zohomail.com duck.com mail.com web.de t-online.de freenet.de laposte.net orange.fr free.fr libero.it mail.ru bk.ru list.ru inbox.ru ya.ru naver.com hanmail.net daum.net docomo.ne.jp ezweb.ne.jp au.com softbank.ne.jp i.softbank.jp rediffmail.com comcast.net verizon.net att.net";

/// mail.example.co.uk → example.co.uk
pub fn base(host: &str) -> String {
    let host = host.to_lowercase();
    let p: Vec<_> = host.split('.').filter(|l| !l.is_empty()).collect();
    let n = if p.len() > 2 && p[p.len() - 1].chars().count() == 2 && ["co", "com", "net", "org", "gov", "edu", "ac"].contains(&p[p.len() - 2]) { 3 } else { 2 };
    p[p.len().saturating_sub(n)..].join(".")
}
