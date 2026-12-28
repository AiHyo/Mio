//! Gmail：收信、看信、挡住追踪。和 Mac 版的 MioMail 一一对应。
pub mod body;
pub mod html;
pub mod imap;
pub mod man;
pub mod mime;
pub mod picture;
pub mod shelf;
mod text;
pub mod track;
pub mod web;

use crate::day::{Day, GMT, Moment};
use crate::subscription::Subscription;
use crate::{brands, icu};
use body::Body;
use imap::Fetched;
use web::Url;

/// 一封邮件的摘要。只有发件人、标题和一行内容，没有正文。
#[derive(Clone, PartialEq, Debug)]
pub struct Letter {
    pub id: u32,
    pub thread: u64,
    pub from: String,
    pub address: String,
    pub subject: String,
    pub snippet: String,
    pub date: Moment,
    pub unread: bool,
}

impl Letter {
    /// 从一条 FETCH 回复拼出一封信，摘要另外取
    pub fn read(f: &Fetched, id: u32, now: Moment) -> Self {
        let head = f.starting("BODY[HEADER").and_then(|t| t.data()).unwrap_or(&[]);
        let (from, address) = mime::sender(&mime::text(&mime::field("From", head).unwrap_or_default(), None));
        Self {
            id,
            thread: f.get("X-GM-THRID").and_then(|t| t.string()).and_then(|s| s.parse().ok()).unwrap_or(0),
            from,
            address,
            subject: mime::header_bytes(&mime::field("Subject", head).unwrap_or_default()),
            snippet: String::new(),
            date: f.get("INTERNALDATE").and_then(|t| t.string()).and_then(|s| date(&s)).unwrap_or(now),
            unread: !f.get("FLAGS").and_then(|t| t.items()).unwrap_or(&[]).iter().any(|t| t.string().is_some_and(|s| s.eq_ignore_ascii_case("\\seen"))),
        }
    }

    /// 是不是同一封信，不管读没读过。换过邮箱，或者 Gmail 重新编过号，同一个编号会是别的信
    pub fn is_same(&self, m: &Self) -> bool { self.id == m.id && self.thread == m.thread && self.date == m.date }

    /// 从谁都能注册的邮箱寄来，多半是人写的，只寄给你
    pub fn is_personal(&self) -> bool { brands::is_personal(&self.address.rsplit('@').next().unwrap_or("").to_lowercase()) }

    /// 说的是不是付款的事。页脚里的不算；正文没取到就只看标题和摘要
    pub fn is_about_paying(&self, body: Option<&Body>) -> bool {
        const WORDS: &[&str] = &["invoice", "payment", "receipt", "billing", "renewal", "renew ", "charged", "账单", "付款", "扣款", "扣费", "续费", "发票", "支付", "欠费", "帳單", "扣費", "續費", "發票", "欠費", "ご請求", "請求書", "請求額", "請求金額", "支払", "領収", "決済", "自動更新"];
        let mut text = self.subject.clone();
        match body {
            None => text = text + "\n" + &self.snippet,
            Some(b) => for b in b.blocks.iter().filter(|b| !b.small) { text = text + "\n" + &b.text(); },
        }
        let text = text.to_lowercase();
        WORDS.iter().any(|w| text.contains(w))
    }

    /// 是不是这个订阅的商家寄来的：同一个牌子，或者名字、网站对得上
    pub fn comes_from(&self, s: &Subscription) -> bool {
        if let Some(b) = s.icon.as_deref().and_then(brands::get).or_else(|| brands::matching(&s.name)) { return brands::matching(&self.from) == Some(b) || brands::sender(&self.from, &self.address) == Some(b); }
        let name = s.name.to_lowercase();
        let Some(first) = text::bits(&name).next().filter(|f| text::count(f) >= if f.is_ascii() { 4 } else { 2 }) else { return false };
        let sites: Vec<&str> = self.address.rsplit('@').next().unwrap_or("").split('.').filter(|p| !p.is_empty()).collect();
        sites[..sites.len().saturating_sub(1)].iter().any(|p| p.replace('-', "") == first) || text::bits(&self.from.to_lowercase()).any(|w| w == first || !first.is_ascii() && w.contains(first))
    }

    /// 在浏览器里打开这封信
    pub fn url(&self, account: &str) -> Option<Url> { page(account, &if self.thread == 0 { "inbox".into() } else { format!("all/{:x}", self.thread) }) }
}

pub fn inbox(account: &str) -> Option<Url> { page(account, "inbox") }

fn page(account: &str, place: &str) -> Option<Url> {
    // 加号要转义，否则会被当成空格
    let user: String = account.bytes().map(|b| if b.is_ascii_alphanumeric() || b"@.-_".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    Url::web(&format!("https://mail.google.com/mail/?authuser={user}#{place}"))
}

/// “17-Jul-2026 02:44:25 -0700”
fn date(s: &str) -> Option<Moment> {
    let p: Vec<&str> = icu::trim(s).split(' ').filter(|p| !p.is_empty()).collect();
    let (d, t): (Vec<&str>, Vec<i64>) = (p.first()?.split('-').collect(), p.get(1)?.split(':').map_while(|n| n.parse().ok()).collect());
    if d.len() != 3 || t.len() != 3 { return None; }
    let (day, year) = (d[0].parse::<i64>().ok()?, d[2].parse::<i64>().ok()?);
    let month = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|m| d[1].eq_ignore_ascii_case(m))? as i64 + 1;
    if !(1..=31).contains(&day) || !(1970..=2999).contains(&year) || !(0..24).contains(&t[0]) || !(0..60).contains(&t[1]) || !(0..=60).contains(&t[2]) { return None; }
    let shift = p.get(2).and_then(|z| Some((z.get(1..)?.parse::<i64>().ok().filter(|n| (0..=1500).contains(n))?, z.starts_with('-')))).map_or(0, |(n, west)| (n / 100 * 3600 + n % 100 * 60) * if west { -1 } else { 1 });
    Some(Day::new(year, month, day).at(0, &GMT) + t[0] * 3600 + t[1] * 60 + t[2] - shift)
}
