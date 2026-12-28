//! 新版：找到了哪一版、装到百分之几、哪一版说过不提。真正去查、去装的是外壳开的小进程，它说一句，这里听一句。
use std::path::PathBuf;

use mio_core::T;
use mio_core::day::Moment;
use mio_core::update::is_newer;

use super::nav::Where;
use super::{App, Order};

const DAY: i64 = 86_400;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stage {
    #[default]
    Idle,
    Checking,
    /// 百分之几
    Working(u32),
}

#[derive(Default)]
pub struct Update {
    pub stage: Stage,
    /// 找到的新版
    pub found: Option<String>,
    /// 首页那张卡片点了叉的是哪一版
    hushed: Option<String>,
    /// 到这时候再查
    next: Moment,
    /// 谁点的，结果说给谁听。空着是顺便看的，没查成也不打扰人
    asker: Option<Where>,
    /// 小进程说的最后一句
    last: String,
    /// 已经在换了，停不得
    pub sure: bool,
    /// 什么时候再查、找到哪一版、哪一版不提，一行一样记在这里
    file: PathBuf,
}
impl Update {
    pub fn is_wanted(&self) -> bool { self.found.is_some() && self.found != self.hushed }
}

impl App {
    pub fn recall_update(&mut self, file: PathBuf) {
        let kept = std::fs::read_to_string(&file).unwrap_or_default();
        let mut lines = kept.lines();
        let next = lines.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        let mut one = || lines.next().filter(|v| is_newer(v, VERSION)).map(str::to_owned);
        self.update = Update { next, found: one(), hushed: one(), file, ..Default::default() };
    }
    fn keep_update(&self) {
        let u = &self.update;
        if let Some(f) = u.file.parent() { let _ = std::fs::create_dir_all(f); }
        let _ = std::fs::write(&u.file, [&*u.next.to_string(), u.found.as_deref().unwrap_or(""), u.hushed.as_deref().unwrap_or("")].join("\n"));
    }
    pub fn hush_update(&mut self) {
        self.update.hushed = self.update.found.clone();
        self.keep_update();
    }

    /// 顺便看一眼，一天最多一次。不另设定时器：换了一天、唤醒、打开面板时来问
    pub fn glance_update(&mut self) {
        let left = self.update.next - self.now();
        // 差得比一天还远，是时钟往回拨过，不照它等
        if self.settings().auto_update && self.update.stage == Stage::Idle && !(1..=DAY).contains(&left) { self.check_update(None); }
    }
    pub fn check_update(&mut self, asker: Option<Where>) {
        if self.update.stage != Stage::Idle { return; }
        (self.update.stage, self.update.asker) = (Stage::Checking, asker);
        self.update.last.clear();
        self.orders.push(Order::Update(false));
    }
    pub fn install_update(&mut self, at: Where) {
        if self.update.stage != Stage::Idle { return; }
        let Some(new) = self.update.found.clone() else { return };
        (self.update.stage, self.update.asker) = (Stage::Working(0), Some(at));
        self.update.last.clear();
        let _ = std::fs::write(self.update_note(), new);
        self.orders.push(Order::Update(true));
    }

    /// 小进程说的一句，空的是说完了
    pub fn hear_update(&mut self, line: &str) {
        let u = &mut self.update;
        if u.stage == Stage::Idle { return; }
        if line.is_empty() { return self.end_update(); }
        if let Some(n) = line.strip_prefix("progress ").and_then(|n| n.parse::<f64>().ok()) { u.stage = Stage::Working((n * 100.0).round() as u32); }
        if line == "installing" { u.sure = true; }
        if line == "swapped" { self.orders.push(Order::Renew); }
        self.update.last = line.into();
    }
    fn end_update(&mut self) {
        let (last, installing) = (std::mem::take(&mut self.update.last), self.update.stage != Stage::Checking);
        (self.update.stage, self.update.sure) = (Stage::Idle, false);
        let found = last.strip_prefix("found ").map(str::to_owned);
        let word = if found.is_some() {
            None
        } else if last == "none" {
            Some(T!("已经是最新版"))
        } else {
            Some(match last.strip_prefix("fail ") {
                Some("2001") => T!("连不上 GitHub，过一会儿再试"),
                Some("1005") => T!("Mio 所在的文件夹不让改，换不了新版"),
                _ => T!("没有更新成，现在这版照常用。也可以自己下载新版"),
            })
        };
        let failed = found.is_none() && last != "none";
        if installing { let _ = std::fs::remove_file(self.update_note()); } else {
            self.update.next = self.now() + if failed { DAY / 24 } else { DAY };
        }
        if found.is_some() || last == "none" { self.update.found = found; }
        self.keep_update();
        if let (Some(at), Some(w)) = (self.update.asker, word) { self.say(Some(at), w, None); }
    }

    /// 正要更新到哪一版。换好以后头一次打开，靠它知道刚更新过
    fn update_note(&self) -> PathBuf { self.store.folder.join("updating.txt") }
    /// 还没换就要退出，就不更新了
    pub fn drop_update(&mut self) { if self.update.stage != Stage::Checking && !self.update.sure { let _ = std::fs::remove_file(self.update_note()); } }
    /// 刚更新完第一次打开，说一声更新到了哪一版；新版开不起来又换回来的，也说一声
    pub fn land_update(&mut self) -> bool {
        let Ok(want) = std::fs::read_to_string(self.update_note()) else { return false };
        let _ = std::fs::remove_file(self.update_note());
        let words = if !is_newer(&want, VERSION) { T!("已更新到 %@", VERSION) } else { T!("没有更新成，现在这版照常用。也可以自己下载新版").into() };
        self.say(Some(Where::Panel), words, None);
        true
    }
}
