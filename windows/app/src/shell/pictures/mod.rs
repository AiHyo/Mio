//! 取信里的图。分给两个小进程，看完那封信就走，常驻的 Mio 不会因此变重：
//! 一个上网去取，取来的不拆；另一个拆开、缩好，但关在箱子里，没有网，也读不到用户的文件。图是别人寄来的，拆它最容易出事。
mod draw;
mod fetch;

use std::io::{PipeReader, PipeWriter, Read, pipe};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use mio_core::mail::picture::{Answer, Order, Parcel, What};
#[cfg(feature = "rehearse")]
use {std::os::windows::io::AsRawHandle, windows::Win32::Foundation::HANDLE, windows::Win32::System::Threading::GetProcessId};
use windows::core::*;

use super::event::{Far, send};
use super::worker::{Bag, launch, result};

pub const FETCH: &str = "--fetch";
pub const DRAW: &str = "--draw";

pub use draw::run as draw;
pub use fetch::run as fetch;

/// 一趟取图。丢掉它，小进程马上就没了
pub struct Courier {
    pub id: usize,
    bag: Option<Arc<Bag>>,
    say: Option<Sender<Parcel>>,
    #[cfg(feature = "rehearse")]
    pid: Arc<std::sync::atomic::AtomicU32>,
}

impl Courier {
    pub fn hire(id: usize) -> Self {
        let (say, orders) = channel();
        let bag = Bag::new(2, 640).ok().map(Arc::new);
        #[cfg(feature = "rehearse")]
        let pid = Arc::<std::sync::atomic::AtomicU32>::default();
        let me = Self { id, bag: bag.clone(), say: Some(say), #[cfg(feature = "rehearse")] pid: pid.clone() };
        thread::spawn(move || {
            let done = bag.ok_or_else(Error::empty).and_then(|bag| {
                let (theirs, mine) = pipe()?;
                let (answers, out) = pipe()?;
                let worker = launch(FETCH, &theirs, &out, Some(&bag), false)?;
                #[cfg(feature = "rehearse")]
                pid.store(unsafe { GetProcessId(HANDLE(worker.as_raw_handle())) }, Ordering::Relaxed);
                drop((theirs, out));
                // 刚开起来就说不要了
                if bag.gone.load(Ordering::SeqCst) { bag.empty(); }
                thread::spawn(move || pass(orders, mine));
                listen(id, answers);
                // 1 是演练时从外面关掉的
                match result(&worker) { 0 | 1 => {} code => super::log(&Error::from_hresult(HRESULT(code as i32))) }
                Ok(())
            });
            if let Err(e) = done { super::log(&e); }
            send(Far::Fetched(id));
        });
        me
    }

    /// 信里自己带着的，内容一起给；网上的让它去取
    pub fn ask(&self, order: Order, data: Option<Vec<u8>>) {
        let what = if data.is_some() { What::Whole } else { What::Ask };
        if let Some(s) = &self.say { let _ = s.send(Parcel { what, order, data: data.unwrap_or_default() }); }
    }
    pub fn done(&mut self) { self.say = None; }

    #[cfg(feature = "rehearse")]
    pub fn pid(&self) -> Option<u32> { self.bag.as_ref().filter(|b| b.is_busy()).map(|_| self.pid.load(Ordering::Relaxed)) }
}
impl Drop for Courier { fn drop(&mut self) { if let Some(b) = &self.bag { b.empty(); } } }

fn pass(orders: Receiver<Parcel>, mut to: PipeWriter) { for p in orders { if p.write(&mut to).is_err() { return; } } }

fn listen(id: usize, mut from: PipeReader) {
    let mut head = [0; Answer::SIZE];
    // 小进程要是被坏图片搞乱了，说个不停，也不跟着往内存里装
    let mut room = 400_000_000usize;
    while from.read_exact(&mut head).is_ok() {
        let Some(a) = Answer::read(&head) else { return };
        let Some(left) = room.checked_sub(a.across as usize * a.down as usize * 4 + 1000) else { return };
        room = left;
        let mut pixels = vec![0; a.across as usize * a.down as usize * 4];
        if from.read_exact(&mut pixels).is_err() { return; }
        send(Far::Picture(id, a, pixels));
    }
}

