//! 收信的线程。换邮箱、重新连接时换一条，旧的走干净了新的才开始。
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use mio_core::day::Moment;
use mio_core::mail::man::{Line, Mailman, News, State};

use super::event::{Far, send};
use super::secrets;
use super::wire::{Server, Signal, Wire};
use crate::model::mail::Job;

/// 演练时把时间整个挪动多少秒
static SHIFT: AtomicI64 = AtomicI64::new(0);
fn clock() -> Moment { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + SHIFT.load(Ordering::Relaxed) }

/// 演练时连本机的假 Gmail，不加密
fn server() -> Server {
    #[cfg(feature = "rehearse")]
    if let Some((host, port)) = std::env::var("MIO_MAIL").ok().as_deref().and_then(|s| s.split_once(':')).and_then(|(h, p)| Some((h.into(), p.parse().ok()?))) { return Server { host, port, secure: false }; }
    Server { host: "imap.gmail.com".into(), port: 993, secure: true }
}

#[derive(Default)]
pub struct Post { last: Option<JoinHandle<()>> }

impl Post {
    /// 没有密码就开不了
    pub fn hire(&mut self, job: Job, shift: i64) -> Option<Line> {
        let trusted = job.password.is_none();
        let password = job.password.or_else(|| secrets::read(&job.account))?;
        let wake = Arc::new(Signal::new().ok()?);
        let line = Line::new({ let wake = wake.clone(); move || wake.set() });
        SHIFT.store(shift, Ordering::Relaxed);
        let (mine, last) = (line.clone(), self.last.take());
        self.last = Some(std::thread::spawn(move || {
            if let Some(l) = last { let _ = l.join(); }
            let tell = move |n| send(Far::Mail(job.term, n));
            match Wire::new(server(), wake) {
                Ok(w) => Mailman::new(w, mine, &job.account, &password, trusted, job.shelf, job.primary_only, clock, tell).run(),
                Err(_) => tell(News::State(State::Offline)),
            }
        }));
        Some(line)
    }
}
