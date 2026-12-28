//! 认账单截图。另开一个小进程去看，看完就走，常驻的 Mio 不会因此变重；图不上网，也不存下来。
mod look;

use std::fs::File;
use std::io::{Read, Write, pipe};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

use mio_core::bills::wire;
use mio_core::day::Day;
use windows::core::*;

use super::event::{Far, send};
use super::worker::{Bag, enclose, result};
use crate::model::scan::Seen;

pub const READ: &str = "--read";
pub use look::run as read;

/// 图最多这么大。8K 屏幕截一张，不压缩有 130 MB
pub const MOST: u64 = 200 << 20;
/// 小进程说：这台电脑没装识别
const BLIND: &[u8] = b"?";

pub enum Shot {
    Data(Vec<u8>),
    File(PathBuf),
}

/// 正在认的一张。丢掉它，小进程马上就没了
pub struct Reader(Option<Arc<Bag>>);
impl Reader {
    /// scale 是屏幕的缩放，拿来猜字有多大
    pub fn new(id: usize, shot: Shot, today: Day, scale: f32) -> Self {
        let bag = Bag::new(1, 1200).ok().map(Arc::new);
        let me = Self(bag.clone());
        thread::spawn(move || {
            let done = bag.ok_or_else(Error::empty).and_then(|b| ask(&b, shot, today, scale));
            if let Err(e) = &done { super::log(e); }
            send(Far::Seen(id, done.unwrap_or(Seen::Failed)));
        });
        me
    }
}
impl Drop for Reader { fn drop(&mut self) { if let Some(b) = &self.0 { b.empty(); } } }

fn ask(bag: &Bag, shot: Shot, today: Day, scale: f32) -> Result<Seen> {
    #[cfg(feature = "rehearse")]
    if super::system::crowd() && let Some(s) = super::play::read(&shot, today) { return Ok(s); }
    let (theirs, mut mine) = pipe()?;
    let (mut from, out) = pipe()?;
    let worker = enclose(&format!("{READ} {} {scale}", today.iso()), &theirs, &out, Some(bag))?;
    drop((theirs, out));
    // 刚开起来就说不要了
    if bag.gone.load(Ordering::SeqCst) { bag.empty(); }
    // 对面坏了，写不进去也没关系，读的时候就知道了
    let _ = match shot {
        Shot::Data(d) => mine.write_all(&d),
        Shot::File(p) => File::open(p).and_then(|f| std::io::copy(&mut f.take(MOST), &mut mine).map(drop)),
    };
    drop(mine);
    let mut answer = vec![];
    from.by_ref().take(1 << 20).read_to_end(&mut answer)?;
    if answer == BLIND { return Ok(Seen::Blind); }
    wire::unpack(&answer).map(Seen::Bills).ok_or_else(|| Error::from_hresult(HRESULT(result(&worker) as i32)))
}
