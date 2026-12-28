//! 给 scripts/mail.py 用：连本机的假 Gmail，听标准输入里的话做事，每有变化说一行。
use std::io::{BufRead, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst}};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mio_core::mail::imap::PicturePart;
use mio_core::mail::man::{Event, Line, Mailman, News, State, Wire};
use mio_core::mail::shelf::Shelf;
use serde_json::{Value, json};

/// 第几条连接的消息。旧连接晚到的不要
struct Plain { port: u16, to: Sender<(usize, Event)>, from: Receiver<(usize, Event)>, line: Option<TcpStream>, turn: usize, online: Arc<AtomicBool>, opened: Arc<AtomicUsize> }

impl Wire for Plain {
    fn open(&mut self, within: Duration, _: &dyn Fn() -> bool) -> bool {
        let Ok(c) = TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), within) else { return false };
        self.turn += 1;
        self.opened.fetch_add(1, SeqCst);
        let (mut r, to, turn) = (c.try_clone().unwrap(), self.to.clone(), self.turn);
        std::thread::spawn(move || {
            let mut b = [0; 65_536];
            while let Ok(n @ 1..) = r.read(&mut b) { if to.send((turn, Event::Data(b[..n].to_vec()))).is_err() { return; } }
            let _ = to.send((turn, Event::Closed));
        });
        self.line = Some(c);
        true
    }
    fn send(&mut self, bytes: &[u8]) -> bool { self.line.as_mut().is_some_and(|l| l.write_all(bytes).is_ok()) }
    fn close(&mut self) { if let Some(l) = self.line.take() { let _ = l.shutdown(Shutdown::Both); } }
    fn wait(&mut self, until: Option<Instant>) -> Event {
        loop {
            let got = match until { Some(t) => self.from.recv_timeout(t.saturating_duration_since(Instant::now())), None => self.from.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            match got {
                Ok((turn, _)) if turn != 0 && (turn != self.turn || self.line.is_none()) => {}
                Ok((_, e)) => return e,
                Err(_) => return Event::Late,
            }
        }
    }
    fn is_online(&self) -> bool { self.online.load(SeqCst) }
}

fn say(v: Value) { println!("{v}"); }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (port, password, trusted, pace) = (args[1].parse().unwrap(), &args[2], args[3] == "1", args[4].parse().unwrap());
    let (primary, shelf) = (args[5] == "1", args.get(6).and_then(|s| Shelf::from_json(s)).unwrap_or_default());
    let (to, from) = channel();
    let (online, opened, poke) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicUsize::new(0)), to.clone());
    let line = Line::new(move || { let _ = poke.send((0, Event::Poke)); });
    let (wire, theirs) = (Plain { port, to: to.clone(), from, line: None, turn: 0, online: online.clone(), opened: opened.clone() }, line.clone());
    let password = password.clone();
    let man = std::thread::spawn(move || Mailman::new(wire, theirs, "me@example.com", &password, trusted, shelf, primary, || SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64, |n| match n {
        News::State(s) => say(json!({"state": match s { State::Connecting => "connecting".into(), State::Live => "live".into(), State::Offline => "offline".into(), State::Refused(w) => format!("refused {w:?}") }})),
        News::Shelf(s, fresh) => say(json!({"shelf": serde_json::from_str::<Value>(&s.to_json()).unwrap(), "fresh": fresh.iter().map(|l| &l.subject).collect::<Vec<_>>()})),
        News::Bodies(all) => say(json!({"bodies": all.keys().collect::<Vec<_>>()})),
        News::Body(reader, b) => say(json!({"reader": reader, "body": b.map(|b| b.text())})),
        News::Picture(reader, d) => say(json!({"reader": reader, "size": d.as_ref().map(Vec::len), "sum": d.map(|d| d.iter().map(|b| *b as u64).sum::<u64>())})),
    }).hurried(pace).run());
    for text in std::io::stdin().lock().lines() {
        let text = text.unwrap();
        let w: Vec<&str> = text.split(' ').collect();
        let number = |i: usize| w[i].parse::<u32>().unwrap();
        match w[0] {
            "check" => line.check(),
            "mark" => line.mark(w[1].split(',').map(|n| n.parse().unwrap()).collect(), w[2] == "1", number(3)),
            "read" => line.read(number(1), number(2), number(3) as usize),
            "picture" => line.picture(PicturePart { number: w[1].into(), id: String::new(), encoding: w[2].into(), size: number(3) as usize, name: String::new(), attached: false }, number(4), number(5), number(6) as usize),
            "leave" => line.leave(number(1) as usize),
            "eye" => line.eye(number(1)),
            "primary" => line.primary_only(w[1] == "1"),
            "net" => { online.store(w[1] == "1", SeqCst); let _ = to.send((0, Event::Road)); }
            "stop" => { let left = line.stop(); say(json!({"left": left.iter().map(|m| json!([m.ids, m.read, m.validity])).collect::<Vec<_>>()})); }
            _ => panic!("{text}"),
        }
    }
    line.stop();
    man.join().unwrap();
    say(json!({"over": opened.load(SeqCst)}));
}
