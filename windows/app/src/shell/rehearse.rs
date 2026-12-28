//! 演练：从标准输入收命令，回答现在画面上有什么。只在测试时编进来。
use std::io::BufRead;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mio_core::mail::man::{Event, Wire as _};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::Shell;
use super::event::{HOME, WM_LINE};
use super::wire::{Server, Signal, Wire};
use crate::ui::node::{Kind, Role};

thread_local! {
    /// 故意弄坏的是什么：开哪种窗口、画画
    static BROKEN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}
pub fn spoil(what: &str) { BROKEN.set(what.into()); }
pub fn broken(what: &str) -> Result<()> { if BROKEN.with_borrow(|b| b.split('+').any(|w| w == what)) { Err(E_FAIL.into()) } else { Ok(()) } }

pub fn listen() {
    // 系统起动的，没有人在那头发命令
    if super::system::argument("--home").is_some() { return; }
    let home = HOME.get().0 as isize;
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
            let _ = unsafe { PostMessageW(Some(HWND(home as _)), WM_LINE, WPARAM(0), LPARAM(Box::into_raw(Box::new(l)) as isize)) };
        }
        let _ = unsafe { PostMessageW(Some(HWND(home as _)), WM_LINE, WPARAM(0), LPARAM(Box::into_raw(Box::new("quit".to_string())) as isize)) };
    });
}

fn memory() -> (f64, f64) {
    let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
    let _ = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &raw mut m as _, m.cb) };
    (m.PrivateUsage as f64 / 1048576.0, m.PrivateWorkingSetSize as f64 / 1048576.0)
}

pub fn line(app: &mut Shell, l: &str) -> Result<()> {
    let (word, rest) = l.split_once(' ').unwrap_or((l, ""));
    match word {
        "open" => {
            let t = crate::art::motion::now();
            app.open()?;
            println!("opened {:.1}", (crate::art::motion::now() - t) * 1000.0);
        }
        "close" => app.close()?,
        "manage" => {
            let t = crate::art::motion::now();
            app.manage(None)?;
            println!("managed {:.1}", (crate::art::motion::now() - t) * 1000.0);
        }
        "mem" => {
            let (private, set) = memory();
            println!("mem {private:.2} {set:.2}");
        }
        "tree" => {
            if let Some(h) = app.top() {
                let k = h.stage.scale;
                let mut p = POINT::default();
                let _ = unsafe { ClientToScreen(h.hwnd, &mut p) };
                let mut all = vec![];
                h.tree.seen(&mut |n| if n.act.is_some() || n.role != Role::None || matches!(n.kind, Kind::Field(_) | Kind::Scroll) { all.push(n); });
                for n in all {
                    let Some((at, clip)) = h.place(n.id) else { continue };
                    let value = if let Kind::Field(f) = &n.kind { f.value.clone() } else { String::new() };
                    let whole = clip.y <= at.y && clip.y + clip.h >= at.y + at.h - 0.5;
                    println!("node {:?}\t{}\t{value}\t{:.0}\t{:.0}\t{:.0}\t{:.0}\t{}\t{}", n.role, n.spoken(), p.x as f32 + at.x * k, p.y as f32 + at.y * k, at.w * k, at.h * k, n.enabled, whole);
                }
            }
            println!("end");
        }
        "hit" => {
            let (x, y) = rest.split_once(' ').unwrap_or(("0", "0"));
            let (x, y): (i32, i32) = (x.parse().unwrap_or(0), y.parse().unwrap_or(0));
            if let Some(h) = app.top().map(|h| h.hwnd) {
                let mut r = RECT::default();
                let _ = unsafe { GetWindowRect(h, &mut r) };
                println!("hit {} {r:?}", unsafe { SendMessageW(h, WM_NCHITTEST, None, Some(LPARAM((y << 16 | x & 0xFFFF) as isize))).0 });
            }
        }
        "card" => match &app.app.show {
            Some(s) => println!("card {:?} {}", s.phase, s.note.title),
            None => println!("card none"),
        },
        "idle" => println!("idle {:.1} {:?}", super::system::idle(), super::system::busy()),
        "dial" => {
            let (host, port) = rest.split_once(' ').unwrap_or((rest, "993"));
            let t = Instant::now();
            let mut w = Wire::new(Server { host: host.into(), port: port.parse().unwrap_or(993), secure: true }, Arc::new(Signal::new()?))?;
            let open = w.open(Duration::from_secs(20), &|| false);
            let took = t.elapsed();
            let words = if open && port != "443" { w.wait(Some(t + Duration::from_secs(20))) } else { Event::Late };
            println!("dial {open} {} {}", took.as_millis(), if let Event::Data(d) = words { String::from_utf8_lossy(&d).trim().to_string() } else { String::new() });
            if open && port != "443" {
                w.send(b"A1 NOOP\r\n");
                println!("dial {}", if let Event::Data(d) = w.wait(Some(Instant::now() + Duration::from_secs(20))) { String::from_utf8_lossy(&d).trim().to_string() } else { String::new() });
            }
        }
        "break" => BROKEN.set(rest.into()),
        "look" => println!("look {:?}", app.app.look),
        "quit" => super::window::leave(),
        _ => println!("unknown {l}"),
    }
    Ok(())
}
