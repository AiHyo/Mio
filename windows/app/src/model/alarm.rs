//! 什么时候提醒。只算，不计时：外壳说清楚眼下的情形，它回答该弹哪些、下次什么时候再来。
use mio_core::day::Moment;
use mio_core::reminders::{Reminder, after_quiet, is_quiet};

use super::App;

/// 任务计划晚这么久，Mio 没能送到时才轮到它。不满一分钟，就不会跨进夜里
pub const SPARE: i64 = 45;
/// 全屏的东西关没关，系统不会来说，隔这么久看一次。只在有提醒压着时才看
const GLANCE: i64 = 30;

/// 面板现在露出来的是什么
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sight {
    #[default]
    Closed,
    Home,
    Away,
}

/// 眼下的情形
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Scene {
    pub locked: bool,
    /// 正在全屏看片、打游戏、放幻灯
    pub full: bool,
    pub sight: Sight,
}

#[derive(PartialEq, Debug)]
pub struct Duty {
    /// 现在该弹的
    pub now: Vec<Reminder>,
    pub next: Moment,
    /// 有到点了却压着的，等一会儿就能弹。夜里压着的不算，要等到早上
    pub held: bool,
}

impl App {
    pub(super) fn is_night(&self, now: Moment) -> bool { self.settings().quiet && is_quiet(now, &*self.zone) }
    fn upcoming(&self, now: Moment) -> Option<Moment> {
        let set = self.settings();
        self.plan().next(self.subs(), now, |s| if s.leads == set.default_leads(s.cycle, true) { set.default_leads(s.cycle, false) } else { s.leads.clone() })
    }

    /// 夜里、锁屏、全屏时先不弹；面板停在别的页面时，等它收起来
    pub fn duty(&mut self, scene: Scene) -> Duty {
        self.refresh_day();
        // 该处理的就摆在首页最上面，都算看到了
        if scene.sight == Sight::Home && !scene.locked { self.reminded(None, None); }
        let now = self.now();
        let waiting: Vec<_> = self.plan().due(self.subs(), now).into_iter().filter(|r| !self.is_showing(r)).collect();
        let night = self.is_night(now);
        let held = !waiting.is_empty() && (night || scene.locked || scene.full || scene.sight == Sight::Away);
        // 过了零点，“明天”就成了“今天”
        let mut next = (self.today + 1).at(0, &*self.zone);
        next = next.min(self.upcoming(now).unwrap_or(Moment::MAX));
        if held && night { next = next.min(after_quiet(now, &*self.zone)); }
        if (held || self.has_fresh()) && !night && scene.full && !scene.locked { next = next.min(now + GLANCE); }
        Duty { now: if held { vec![] } else { waiting }, next: next.max(now + 1), held: held && !night }
    }

    /// Mio 没开着时，系统该在什么时候把它叫起来。leaving 是马上要退出了：压着没弹的也要交代好，夜里的等到早上
    pub fn spare(&self, leaving: bool) -> Option<Moment> {
        let now = self.now();
        let next = self.upcoming(now).map(|m| m + SPARE);
        if self.plan().due(self.subs(), now).is_empty() { return next; }
        let soon = if leaving { now + 60 } else if self.is_night(now) { now } else { return next };
        let soon = if self.is_night(soon) { after_quiet(soon, &*self.zone) + SPARE } else { soon };
        Some(next.map_or(soon, |n| n.min(soon)))
    }
}
