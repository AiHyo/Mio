//! 照剧本演：Mac 版那几十个场景原样拿来考 Windows 版。命令和 Mac 版的演练一样，一次能同时演好几份。
use std::cell::RefCell;

use serde_json::{Value, json};
use windows::Win32::Security::Credentials::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::event::{Event, post};
use super::{Shell, rehearse, secrets, speak};
use crate::App;
use crate::art::tray::Dot;
use crate::model::{Order, Pane};
use crate::model::mail::Tab;
use crate::model::nav::{Page, Where, key};
use crate::model::note::Phase;
use crate::ui::host::Host;
use crate::ui::node::{Kind, Node, Role};

thread_local! {
    /// 最后去了哪个网页、复制了什么：演的时候只记下来，不真的去
    static WENT: RefCell<String> = const { RefCell::new(String::new()) };
    static COPIED: RefCell<String> = const { RefCell::new(String::new()) };
    /// 交给系统弹的：是不是邮件、标题、点了正文送回来的话
    static TOLD: RefCell<Vec<(bool, String, String)>> = const { RefCell::new(vec![]) };
}
pub fn went(link: &str) { WENT.set(link.into()); }
pub fn copied(words: &str) { COPIED.set(words.into()); }
pub fn told(mail: bool, title: &str, words: String) { TOLD.with_borrow_mut(|t| t.push((mail, title.into(), words))); }
pub fn sweep(mail: bool) { TOLD.with_borrow_mut(|t| t.retain(|x| x.0 != mail)); }

/// 上次连好的那个邮箱，密码先替它放好
pub fn prepare(app: &App) {
    if let (Some(a), Ok(p)) = (&app.settings().mail_account, std::env::var("MIO_PASS")) { let _ = secrets::save(a, &p); }
}

/// 凭据管理器里有哪几个
fn kept() -> Vec<String> {
    let (mut n, mut all) = (0, std::ptr::null_mut());
    let start = secrets::name("").to_string_lossy();
    unsafe {
        if CredEnumerateW(&HSTRING::from(format!("{start}*")), None, &mut n, &mut all).is_err() { return vec![]; }
        let names = (0..n as usize).map(|i| (**all.add(i)).TargetName.to_string().unwrap_or_default().replace(&start, "")).collect();
        CredFree(all.cast());
        names
    }
}

fn state(s: &Shell) -> Value {
    let a = &s.app;
    let show = a.show.as_ref().filter(|s| !matches!(s.phase, Phase::Hidden | Phase::Shrink | Phase::Gone));
    let ready = a.mail.ready_ids();
    json!({
        "卡片": show.map_or("", |s| &s.note.title),
        "内容": show.map_or(&[][..], |s| &s.note.lines),
        "待处理": a.due_count(),
        "图标": match s.tray.dot() { Dot::None => "", Dot::Blue => "蓝", Dot::Red => "红" },
        "面板": s.panel.as_ref().is_some_and(|p| !p.is_closing()),
        "停在": a.panel.pages.iter().map(|p| match p.page {
            Page::Letter(_) => format!("信 {}", a.reading.as_ref().map_or("", |r| &r.letter.subject)),
            p => format!("{p:?}").to_lowercase(),
        }).collect::<Vec<_>>(),
        "去了": WENT.with_borrow(String::clone),
        "复制了": COPIED.with_borrow(String::clone),
        "提示": a.panel.toast.as_ref().map_or("", |t| &t.text),
        "问": a.panel.ask.as_ref().map_or("", |t| &t.title),
        "邮箱": format!("{:?}", a.mail.state).to_lowercase(),
        "钥匙串": kept(),
        "未读": a.mail.unread().len(),
        "系统弹了": TOLD.with_borrow(|t| t.iter().map(|x| x.1.clone()).collect::<Vec<_>>()),
        "取好": a.mail.letters.iter().filter(|l| ready.contains(&l.id)).map(|l| &l.subject).collect::<Vec<_>>(),
        "信": a.mail.letters.iter().map(|l| json!([l.from, l.subject, l.snippet, if l.unread { "未读" } else { "已读" }])).collect::<Vec<_>>(),
    })
}

/// 名字对得上、能点的那一样。先找一字不差的，再找含着的
fn seek(s: &mut Shell, name: &str, fits: impl Fn(&Node) -> bool) -> std::result::Result<(windows::Win32::Foundation::HWND, u64), String> {
    for exact in [true, false] {
        for h in s.hosts() {
            let (mut found, mut gray) = (None, false);
            for n in shown(h) {
                let words = n.spoken();
                if !fits(n) || !(if exact { words == name } else { words.contains(name) }) { continue; }
                if n.enabled { found = found.or(Some(n.id)); } else { gray |= exact; }
            }
            if let Some(id) = found { return Ok((h.hwnd, id)); }
            if gray { return Err(format!("“{name}”是灰的")); }
        }
    }
    Err(format!("找不到 {name}"))
}
/// 读屏软件看得到的那些
fn shown(h: &Host) -> Vec<&Node> {
    let mut out = vec![];
    speak::gather(h.tree.trapped().unwrap_or(&h.tree), false, &mut out);
    out
}

pub fn line(s: &mut Shell, l: &str) -> Result<()> {
    let (word, rest) = l.split_once(' ').unwrap_or((l, ""));
    let letter = |s: &Shell| rest.parse::<usize>().ok().and_then(|i| s.app.mail.letters.get(i).cloned());
    match word {
        "open" => {
            match rest { "mail" => s.obey(Order::Mail(None)), "add" => s.obey(Order::Add), _ => s.open() }?;
        }
        "tab" => s.app.turn_to(if rest == "mail" { Tab::Mail } else { Tab::Subs }),
        "fold" => s.app.fold(),
        "window" => {
            let pane = match rest { "mail" => Pane::Mail, "cards" => Pane::Cards, "remind" => Pane::Remind, "look" => Pane::Look, "general" => Pane::General, _ => Pane::Subs };
            s.manage(Some(pane))?;
        }
        "shut" => s.shut()?,
        "new" => {
            let d = s.app.draft(rest, None, None);
            s.app.start(d, Where::Panel);
        }
        "back" => { s.app.back(Where::Panel); }
        "aside" => s.app.set_aside(),
        "read" => if let Some(l) = letter(s) { s.app.show_letter(&l); },
        "eye" => if let Some(l) = letter(s) { s.app.eye(&l, true); },
        "cursor" => s.app.over = s.app.subs().iter().find(|x| x.name.starts_with(rest)).map(|x| x.id),
        "stale" => s.app.mail.age(),
        "wake" => post(Event::Woke),
        "lock" => s.handle(Event::Session(WTS_SESSION_LOCK))?,
        "unlock" => s.handle(Event::Session(WTS_SESSION_UNLOCK))?,
        "jump" => {
            s.app.shift += rest.parse::<i64>().unwrap_or(0);
            s.app.edited = true;
        }
        "key" => rehearse::spoil(if rest == "full" { "secret" } else { "" }),
        "click" => if let Some((_, _, words)) = TOLD.with_borrow_mut(Vec::pop) { s.app.clicked(&words); },
        "press" => match seek(s, rest, |n| n.act.is_some() || matches!(n.kind, Kind::Field(_))) {
            Ok((h, id)) => {
                let act = s.host(h, |a| a.press(id))?;
                let menu = act.is_some() && s.is_menu(h);
                s.act(act);
                if menu { s.menu = None; }
            }
            Err(why) => println!("没按到 {why}"),
        },
        "fill" => {
            let (name, words) = rest.split_once('\t').unwrap_or((rest, ""));
            match seek(s, name, |n| matches!(n.kind, Kind::Field(_))) {
                Ok((h, id)) => {
                    let act = s.host(h, |a| Ok(a.fill(id, words.into())))?;
                    s.act(act);
                }
                Err(why) => println!("没按到 {why}"),
            }
        }
        "roll" => if let Some(p) = s.panel.as_mut() {
            let mut last = None;
            p.host.tree.seen(&mut |n| if matches!(n.kind, Kind::Scroll) { last = Some(n.id); });
            if let Some(id) = last { p.host.roll(id, rest.parse().unwrap_or(0.0), false)?; }
        },
        "text" => for h in s.hosts() {
            for n in shown(h) {
                println!("字 {}", json!(n.spoken()));
                if let Some(t) = n.tip.as_deref().filter(|_| n.role == Role::Link) { println!("去处 {}", json!([n.address.as_deref(), t])); }
            }
        },
        "state" => println!("状态 {}", state(s)),
        "pics" => if let Some(r) = &s.app.reading && let (Some(b), Some(a)) = (&r.body, s.app.mail.album(&r.letter)) {
            let all: Vec<_> = b.pictures().map(|p| match (a.shot(p).print.as_ref().and(a.shot(p).size), a.is_shut(p, s.app.reach()), a.is_gone(p, s.app.reach())) {
                (Some((w, h)), ..) => format!("{}×{}", w as i64, h as i64),
                (_, true, _) => "没取".into(),
                (_, _, true) => "没有".into(),
                _ => "等".into(),
            }).collect();
            println!("图 {}", all.join(" "));
        },
        "helpers" => {
            println!("我 {}", std::process::id());
            for p in s.couriers.iter().filter_map(|c| c.pid()) { println!("小进程 {p}"); }
        }
        "focus" => if let Some(p) = s.panel.as_mut() && let Some(id) = p.host.tagged(key(rest)) { p.host.focus_on(id)?; },
        "close" => s.close()?,
        "" => {}
        _ => return rehearse::line(s, l),
    }
    s.stale = true;
    Ok(())
}
