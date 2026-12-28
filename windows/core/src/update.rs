//! 新版的清单：哪一版、去哪取、内容的指纹。签名对不上的一个字都不看。只算，不上网。
use serde_json::Value;

/// 清单跟着最新那次发布走
pub const FEED: &str = "https://github.com/AiHyo/Mio/releases/latest/download/mio-windows.json";
pub const PAGE: &str = "https://github.com/AiHyo/Mio/releases/latest";
/// 安装包只从这里取
const SHELF: &str = "https://github.com/AiHyo/Mio/releases/download/";
/// 安装包最多这么大
pub const MOST: usize = 64 << 20;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub size: usize,
    /// SHA-256
    pub print: [u8; 32],
}

impl Release {
    /// signed 回答这段话和签名对不对得上
    pub fn read(data: &[u8], signed: impl Fn(&[u8], &[u8; 64]) -> bool) -> Option<Self> {
        let outer: Value = serde_json::from_slice(data).ok()?;
        let words = outer["release"].as_str()?;
        if !signed(words.as_bytes(), &bytes(outer["signature"].as_str()?)?) { return None; }
        let v: Value = serde_json::from_str(words).ok()?;
        let new = Self { version: v["version"].as_str()?.into(), url: v["url"].as_str()?.into(), size: usize::try_from(v["size"].as_u64()?).ok()?, print: bytes(v["sha256"].as_str()?)? };
        (parts(&new.version).is_some() && new.url.starts_with(SHELF) && new.size <= MOST).then_some(new)
    }
}

/// new 是不是比 old 新。旧的清单再拿出来骗不了人
pub fn is_newer(new: &str, old: &str) -> bool { parts(new).is_some_and(|n| parts(old).is_some_and(|o| n > o)) }
fn parts(v: &str) -> Option<Vec<u32>> {
    let mut all = v.split('.').map(|n| n.parse().ok()).collect::<Option<Vec<u32>>>()?;
    while all.last() == Some(&0) { all.pop(); }
    Some(all)
}

/// 两个字一个字节的十六进制
pub fn bytes<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != N * 2 || !s.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let mut out = [0; N];
    for (o, i) in out.iter_mut().zip(0..) { *o = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?; }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(url: &str, size: usize) -> String {
        let release = serde_json::json!({ "version": "0.3.0", "url": url, "size": size, "sha256": "ab".repeat(32) }).to_string();
        serde_json::json!({ "release": release, "signature": "07".repeat(64) }).to_string()
    }

    #[test]
    fn only_signed_and_from_github() {
        let good = "https://github.com/AiHyo/Mio/releases/download/v0.3.0/Mio-0.3.0-Windows.exe";
        let r = Release::read(sheet(good, 3_000_000).as_bytes(), |words, sign| words.starts_with(b"{") && *sign == [7; 64]).unwrap();
        assert_eq!((&*r.version, r.size, r.print), ("0.3.0", 3_000_000, [0xab; 32]));
        assert!(Release::read(sheet(good, 3_000_000).as_bytes(), |_, _| false).is_none(), "签名不对");
        for (url, size) in [("https://example.com/Mio.exe", 9), ("http://github.com/AiHyo/Mio/releases/download/v1/a.exe", 9), ("https://github.com/Other/Mio/releases/download/v1/a.exe", 9), (good, MOST + 1)] {
            assert!(Release::read(sheet(url, size).as_bytes(), |_, _| true).is_none(), "{url} {size}");
        }
        for bad in ["", "[]", "{}", r#"{"release":"{}","signature":"zz"}"#] { assert!(Release::read(bad.as_bytes(), |_, _| true).is_none(), "{bad}"); }
    }

    #[test]
    fn newer() {
        for (a, b) in [("0.3.0", "0.2.9"), ("0.10", "0.9.9"), ("1.0", "0.99.1"), ("0.2.0.1", "0.2")] { assert!(is_newer(a, b) && !is_newer(b, a), "{a} {b}"); }
        assert!(!is_newer("0.2", "0.2.0") && !is_newer("0.2.0", "0.2"), "一样新");
        assert!(!is_newer("x", "0.1") && !is_newer("9.9-beta", "0.1") && !is_newer("", "0.1"));
    }
}
