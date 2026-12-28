//! 一封信里的图。信里自己带着的，点开信就取；网上的，答应了才取。取到一张摆一张；只在内存里，不写进硬盘。
use std::collections::HashSet;
use std::rc::Rc;

use mio_core::mail::body::{Body, Picture, Source};
use mio_core::mail::imap::PicturePart;
use mio_core::mail::picture::{Answer, Order};

use crate::ui::print::Print;

/// 网上的图取到哪一步：一张不取、取谁来都一样的、全取。追踪用的早就拿掉了，哪一步都没有
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Reach {
    #[default]
    None,
    Common,
    All,
}
impl Reach {
    pub const ALL: [Self; 3] = [Self::None, Self::Common, Self::All];
}

/// 一张图。先知道多大，再有样子
pub struct Shot {
    pub size: Option<(f64, f64)>,
    pub print: Option<Rc<Print>>,
    missing: bool,
    /// 透明的图，看得见的部分有多亮，0 到 255；不透明的是 -1
    pub tone: i32,
}

/// 整张卡片多宽，里面的字多宽
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Room {
    pub card: f64,
    pub inner: f64,
    /// 一个点有几个像素
    pub scale: f64,
}

/// 要从邮箱里取的，和取来以后画多大
type Own = (Order, PicturePart);

pub struct Album {
    shots: Vec<Shot>,
    /// 已经有要紧的图露出来了
    pub started: bool,
    telling: HashSet<usize>,
    /// 每张要到哪一步才取
    needs: Vec<Reach>,
    from: Vec<Source>,
}

/// 一封信的图最多占这么多内存，再来的不要
const MOST: usize = 100_000_000;

impl Album {
    /// personal 是从私人邮箱寄来的。这种信只寄给你一个人，网上的图不管叫什么，来取的都只会是你
    pub fn new(body: &Body, personal: bool) -> Self {
        let needs: Vec<_> = body.pictures().map(|p| if !matches!(p.source, Source::Web(_)) { Reach::None } else if personal || p.common().is_none() { Reach::All } else { Reach::Common }).collect();
        Self { shots: needs.iter().map(|_| Shot { size: None, print: None, missing: false, tone: -1 }).collect(), started: false, telling: body.telling().iter().map(|p| p.id).collect(), needs, from: body.pictures().map(|p| p.source.clone()).collect() }
    }
    pub fn len(&self) -> usize { self.shots.len() }
    /// 是不是同一封信。答应取哪些图，换了一封就不算数
    pub fn is_like(&self, other: &Self) -> bool { self.needs == other.needs && self.from == other.from }
    pub fn shot(&self, p: &Picture) -> &Shot { &self.shots[p.id] }

    /// 没答应取，也没有现成的
    pub fn is_shut(&self, p: &Picture, reach: Reach) -> bool { self.needs[p.id] > reach && self.shots[p.id].print.is_none() }
    /// 不画图，只写说明：没答应取，或者没取到
    pub fn is_gone(&self, p: &Picture, reach: Reach) -> bool { self.shots[p.id].missing || self.is_shut(p, reach) }
    /// 可能认得出你的，还有几张没取
    pub fn risky(&self) -> usize { self.needs.iter().zip(&self.shots).filter(|(n, s)| **n == Reach::All && s.print.is_none()).count() }
    /// 接下来该问放到哪一步，空着是不用问。一张都没答应的时候，只差几个小图标的也不问
    pub fn next(&self, reach: Reach) -> Option<Reach> {
        if reach == Reach::Common { return (self.risky() > 0).then_some(Reach::All); }
        let want: Vec<_> = self.telling.iter().filter(|i| self.needs[**i] > reach && self.shots[**i].print.is_none()).map(|i| self.needs[*i]).collect();
        want.iter().min().copied()
    }
    /// 答应取的里面，有要紧的
    pub fn is_due(&self, reach: Reach) -> bool { self.telling.iter().any(|i| self.needs[*i] <= reach) }
    /// 信里自己带着的，还有没取来的
    pub fn has_own_left(&self) -> bool { self.needs.iter().zip(&self.shots).any(|(n, s)| *n == Reach::None && s.print.is_none()) }

    pub fn weight(&self) -> usize { self.shots.iter().filter_map(|s| s.print.as_ref()).map(|p| p.weight()).sum() }
    /// 图放掉，只记得多大。下次点开，位置先留好
    pub fn rest(&mut self) {
        for s in &mut self.shots { (s.print, s.missing) = (None, false); }
        self.started = false;
    }

    fn order(p: &Picture, (room, inner): (f64, f64), scale: f64) -> Order { Order { id: p.id, from: String::new(), size: p.size, room, inner, scale } }
    /// 画多大。还没取来的先按信里写的留位置，没写的猜一个
    pub fn size(&self, p: &Picture, room: (f64, f64), scale: f64) -> (f64, f64) {
        if let Some(s) = self.shots[p.id].size { return s; }
        let w = p.size.width.or(p.size.height.map(|h| h * 3.0)).unwrap_or(600.0);
        Self::order(p, room, scale).fit(w, p.size.height.unwrap_or(if p.is_small() { w } else { w / 3.0 }))
    }

    /// 这一步该取哪些：网上的，和要从邮箱里取的。已经有的不再取
    pub fn wants(&mut self, body: &Body, step: Reach, room: Room) -> (Vec<Order>, Vec<Own>) {
        let (mut web, mut own) = (vec![], vec![]);
        for b in body.blocks.iter().filter(|b| !b.pictures.is_empty()) {
            for (p, r) in b.pictures.iter().zip(b.rooms(room.card, room.inner)) {
                if self.shots[p.id].print.is_some() || self.needs[p.id] != step { continue; }
                let order = Self::order(p, r, room.scale);
                match &p.source {
                    Source::Web(url) => web.push(Order { from: p.common().as_ref().unwrap_or(url).to_string(), ..order }),
                    Source::Part(part) => own.push((order, part.clone())),
                    Source::Cid(_) => continue,
                }
                self.shots[p.id].missing = false;
            }
        }
        (web, own)
    }

    /// 交回来一张。先只有大小，再来一次才有样子
    pub fn place(&mut self, a: Answer, pixels: Vec<u8>) {
        let weight = self.weight();
        let Some(s) = self.shots.get_mut(a.id) else { return };
        if a.width == 0.0 {
            s.missing = true;
            return;
        }
        s.size = Some((a.width, a.height));
        if a.across == 0 || weight + pixels.len() > MOST { return; }
        (s.tone, s.print) = (a.tone, Some(Rc::new(Print::new(a.across, a.down, pixels))));
        self.started |= self.telling.contains(&a.id);
    }

    /// 这一步取完了，没来的就是没取到。回答要紧的有几张没取到，那些一两个点大的不算
    pub fn finish(&mut self, step: Reach) -> usize {
        for (s, _) in self.shots.iter_mut().zip(&self.needs).filter(|(s, n)| s.print.is_none() && **n == step) { s.missing = true; }
        self.telling.iter().filter(|i| self.needs[**i] == step && self.shots[**i].print.is_none() && self.shots[**i].size.is_none_or(|(w, h)| w.min(h) > 2.0)).count()
    }
}
