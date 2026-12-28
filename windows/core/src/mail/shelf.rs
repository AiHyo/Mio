use serde_json::{Value, json};

use super::Letter;

/// 记在本机的进度和摘要，没有正文
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shelf {
    pub account: String,
    pub validity: u32,
    pub next: u32,
    pub letters: Vec<Letter>,
    /// 已经列出来、还没提醒过的
    pub untold: Vec<u32>,
}

impl Shelf {
    pub fn to_json(&self) -> String {
        let letters: Vec<_> = self.letters.iter().map(|l| json!({"id": l.id, "thread": l.thread.to_string(), "from": l.from, "address": l.address, "subject": l.subject, "snippet": l.snippet, "date": l.date, "unread": l.unread})).collect();
        json!({"account": self.account, "validity": self.validity, "next": self.next, "letters": letters, "untold": self.untold}).to_string()
    }

    /// 坏了就当没有，重新列一遍
    pub fn from_json(text: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        let word = |v: &Value, k: &str| v[k].as_str().map(str::to_string);
        let number = |v: &Value, k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok());
        Some(Self {
            account: word(&v, "account")?,
            validity: number(&v, "validity")?,
            next: number(&v, "next")?,
            untold: v["untold"].as_array().into_iter().flatten().filter_map(|n| n.as_u64()?.try_into().ok()).collect(),
            letters: v["letters"].as_array()?.iter().map(|l| Some(Letter { id: number(l, "id")?, thread: l["thread"].as_str()?.parse().ok()?, from: word(l, "from")?, address: word(l, "address")?, subject: word(l, "subject")?, snippet: word(l, "snippet")?, date: l["date"].as_i64()?, unread: l["unread"].as_bool()? })).collect::<Option<_>>()?,
        })
    }
}
