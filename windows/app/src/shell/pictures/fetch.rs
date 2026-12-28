//! 上网取图的小进程。取来的不拆，原样交给关在箱子里的那个。
use std::io::pipe;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use mio_core::mail::picture::{Parcel, What, site};
use mio_core::mail::web::Url;
use windows::Win32::System::Console::*;

use super::super::web::{self, Line, Want};
use super::super::worker;

/// 一张最多这么多字节，一封信加起来最多这么多
const HEAVIEST: usize = 12_000_000;
const MOST: usize = 60_000_000;
/// 开头这么多里还没写着多大的，就不猜了
const HEAD: usize = 300_000;

pub fn run() -> std::io::Result<()> {
    let (theirs, mine) = pipe()?;
    let worker = worker::enclose(super::DRAW, &theirs, &*worker::end(STD_OUTPUT_HANDLE), None)?;
    drop(theirs);
    // 拆图的走了，Mio 才听得出来
    drop(std::mem::ManuallyDrop::into_inner(worker::end(STD_OUTPUT_HANDLE)));
    let desk = Mutex::new(mine);
    let hand = |p: Parcel| if p.write(&mut *desk.lock().unwrap()).is_err() { std::process::exit(worker::result(&worker) as i32) };
    let session = web::open();
    let eaten = AtomicUsize::new(0);
    let (ask, asked) = channel();
    let asked = Mutex::new(asked);
    thread::scope(|s| {
        // 上面的先取
        for _ in 0..8 {
            s.spawn(|| loop {
                let Ok(order) = asked.lock().unwrap().recv() else { return };
                let order: mio_core::mail::picture::Order = order;
                let data = session.as_ref().and_then(|s| fetch(s, &site(&order.from)?, &eaten, &|head| hand(Parcel { what: What::Head, order: order.clone(), data: head.into() })));
                hand(Parcel { what: if data.is_some() { What::Whole } else { What::Lost }, order, data: data.unwrap_or_default() });
            });
        }
        let mut from = worker::end(STD_INPUT_HANDLE);
        while let Ok(p) = Parcel::read(&mut *from) { if p.what == What::Ask && !(cfg!(feature = "rehearse") && p.order.from.contains(' ')) { let _ = ask.send(p.order); } else { hand(p); } }
        drop(ask);
    });
    drop(desk);
    std::process::exit(worker::result(&worker) as i32)
}

fn fetch(session: &Line, from: &Url, eaten: &AtomicUsize, early: &dyn Fn(&[u8])) -> Option<Vec<u8>> {
    let (mut data, mut told) = (vec![], 0);
    let want = Want { accept: "image/webp,image/png,image/jpeg,image/gif,*/*;q=0.5", allow: &|_| true, until: Instant::now() + Duration::from_secs(60) };
    web::fetch(session, from, &want, &mut |whole, piece| {
        if whole.is_some_and(|n| n > HEAVIEST as u32) { return false; }
        data.extend_from_slice(piece);
        if data.len() > HEAVIEST || eaten.fetch_add(piece.len(), Ordering::Relaxed) > MOST { return false; }
        // 图还在路上，开头那点已经写着多大了，先递过去看看
        if data.len() < HEAD && data.len() > told * 4 {
            told = data.len();
            early(&data);
        }
        true
    })
    .ok()?;
    Some(data)
}
