//! 读账单截图的小进程：解开图，用 Windows 自带的识别看六遍，合成一页，认出是哪个订阅，交了就走。关在箱子里，没有网。
use std::borrow::Cow;
use std::f32::consts::PI;
use std::io::{Read, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use mio_core::bills::eye::{Look, letter, merge};
use mio_core::bills::{Area, Bill, Scrap, wire};
use mio_core::day::Day;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Console::*;
use windows::core::*;

use super::super::imaging::{Tools, kind, size, turn};
use super::super::worker::end;
use super::{BLIND, MOST};

/// 识别最拿手的字有多高，和还认得好的范围
const BEST: f64 = 27.5;
const GOOD: std::ops::Range<f64> = 21.0..34.0;
/// 放大以后，一次最多看这么高的一截
const BAND: f64 = 4000.0;
/// 相邻两截重叠的部分，按放大以后算。要装得下一行大字
const LAP: f64 = 200.0;

pub fn run() -> std::io::Result<()> {
    let mut args = std::env::args().skip(2);
    let (today, scale) = (args.next().and_then(|d| Day::parse(&d)), args.next().and_then(|s| s.parse::<f64>().ok()));
    let mut data = vec![];
    Read::take(&mut *end(STD_INPUT_HANDLE), MOST).read_to_end(&mut data)?;
    let bills = read(&data, today.ok_or_else(Error::empty)?, scale.unwrap_or(1.0))?;
    end(STD_OUTPUT_HANDLE).write_all(&bills.map_or(BLIND.to_vec(), |b| wire::pack(&b)))
}

/// 这台电脑没装识别的，返回空
fn read(data: &[u8], today: Day, scale: f64) -> Result<Option<Vec<Bill>>> {
    let page = Page::open(data)?;
    let Some(eye) = eye() else { return Ok(None) };
    // 先照屏幕的缩放猜字有多大，猜得不对再照看到的调
    let mut z = 2.0 / scale;
    let mut first = page.look(&eye, Pass::plain(z))?;
    for _ in 0..2 {
        let Some(tall) = letter(&first).filter(|t| !GOOD.contains(&(t * z))) else { break };
        z = (BEST / tall).clamp(0.2, 4.0);
        first = page.look(&eye, Pass::plain(z))?;
    }
    let rest = [Pass { z: z * 1.25, ..Pass::soft(z) }, Pass { gamma: true, ..Pass::soft(z) }, Pass { wide: 1.2, ..Pass::plain(z) }, Pass { wide: 1.45, ..Pass::soft(z) }, Pass { wide: 1.6, ..Pass::soft(z) }];
    let (next, seen) = (AtomicUsize::new(0), Mutex::new(vec![(0, Ok(first))]));
    thread::scope(|s| {
        for _ in 0..rest.len().min(thread::available_parallelism().map_or(2, |n| n.get())) {
            s.spawn(|| {
                // 一个识别器同时只能看一张，各用各的
                let eye = self::eye();
                while let Some(p) = rest.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let l = eye.as_ref().ok_or_else(Error::empty).and_then(|e| page.look(e, *p));
                    seen.lock().unwrap().push((p.order(), l));
                }
            });
        }
    });
    let mut seen = seen.into_inner().unwrap();
    seen.sort_by_key(|s| s.0);
    // 少看了一遍，合出来的就不可靠了，宁可说没看成
    let seen = seen.into_iter().map(|s| s.1).collect::<Result<Vec<_>>>()?;
    Ok(Some(Bill::read(&merge(&seen), today)))
}

/// 按用户的语言选。选到只认拉丁字母的，看看有没有中日韩的，那些两样都认
fn eye() -> Option<OcrEngine> {
    let own = OcrEngine::TryCreateFromUserProfileLanguages().ok();
    let asian = |l: &windows::Globalization::Language| l.LanguageTag().is_ok_and(|t| ["zh", "ja", "ko"].iter().any(|k| t.to_string_lossy().starts_with(k)));
    if own.as_ref().is_some_and(|e| e.RecognizerLanguage().is_ok_and(|l| asian(&l))) { return own; }
    OcrEngine::AvailableRecognizerLanguages().ok().and_then(|all| all.into_iter().find(asian)).and_then(|l| OcrEngine::TryCreateFromLanguage(&l).ok()).or(own)
}

/// 看一遍的办法：放大几倍、横着再拉宽几成、边缘要不要锐一点、要不要压暗
#[derive(Clone, Copy)]
struct Pass { z: f64, wide: f64, crisp: bool, gamma: bool }
impl Pass {
    fn plain(z: f64) -> Self { Self { z, wide: 1.0, crisp: true, gamma: false } }
    fn soft(z: f64) -> Self { Self { crisp: false, ..Self::plain(z) } }
    /// 合的时候谁先谁后有讲究：没拉宽的在前
    fn order(self) -> u32 { (self.wide * 100.0) as u32 + u32::from(self.gamma) }
}

/// 一张图，每一点是红绿蓝加起来，0 到 765
struct Page { w: usize, h: usize, p: Vec<u16> }
impl Page {
    fn open(data: &[u8]) -> Result<Self> {
        let (data, kind) = unpacked(data);
        let tools = Tools::new()?;
        let frame = tools.open(&data, kind)?;
        let (w, h) = size(&frame).ok_or_else(Error::empty)?;
        let (w, h) = (w as usize, h as usize);
        let from = tools.upright(tools.convert(&frame.cast()?, &GUID_WICPixelFormat32bppBGRA)?, turn(&frame))?;
        // 一截一截地取，整张摊开太占内存
        let (mut p, mut clear, mut row) = (Vec::with_capacity(w * h), Vec::with_capacity(w * h), vec![]);
        for y in (0..h).step_by(256) {
            let tall = 256.min(h - y);
            row.resize(w * tall * 4, 0);
            unsafe { from.CopyPixels(&WICRect { X: 0, Y: y as i32, Width: w as i32, Height: tall as i32 }, w as u32 * 4, &mut row)?; }
            for c in row.as_chunks::<4>().0 {
                p.push(u16::from(c[0]) + u16::from(c[1]) + u16::from(c[2]));
                clear.push(255 - c[3]);
            }
        }
        // 透明的地方当白纸。整张都写着透明的，是截图工具没管这一格
        if clear.iter().any(|c| *c < 255) { for (p, c) in p.iter_mut().zip(&clear) { *p = ((u32::from(*p) * (255 - u32::from(*c)) + 765 * u32::from(*c)) / 255) as u16; } }
        Ok(Self { w, h, p })
    }

    fn look(&self, eye: &OcrEngine, p: Pass) -> Result<Look> {
        let most = f64::from(OcrEngine::MaxImageDimension()?);
        let (zx, zy) = ((p.z * p.wide).min(most / self.w as f64), p.z);
        let ax = axis(self.w, (self.w as f64 * zx).round().max(1.0) as usize, p.crisp);
        let ink: Vec<f32> = (0..=765).map(|v| { let v = v as f32 / 765.0; if p.gamma { v.powf(1.6) } else { v } }).collect();
        let (step, lap) = ((BAND - LAP) / zy, LAP / zy);
        let mut lines = vec![];
        for i in 0..(((self.h as f64 - lap) / step).ceil() as usize).max(1) {
            let top = (i as f64 * step) as usize;
            let tall = ((step + lap) as usize).min(self.h - top);
            let seen = self.strip(top, tall, &ax, (tall as f64 * zy).round().max(1.0) as usize, p.crisp, &ink).and_then(|(w, h, b)| ask(eye, w, h, &b))?;
            // 重叠的地方两截都看见了，各管一半
            let own = if i == 0 { 0.0 } else { top as f64 + lap / 2.0 }..if top + tall == self.h { f64::MAX } else { top as f64 + step + lap / 2.0 };
            for l in seen {
                let l: Vec<Scrap> = l.into_iter().map(|(text, r)| Scrap { text, area: Area { x: f64::from(r.X) / zx, y: f64::from(r.Y) / zy + top as f64, w: f64::from(r.Width) / zx, h: f64::from(r.Height) / zy } }).collect();
                if l.iter().map(|s| s.area).reduce(Area::union).is_some_and(|a| own.contains(&a.mid())) { lines.push(l); }
            }
        }
        Ok(Look { plain: p.wide == 1.0, lines })
    }

    /// 把 top 往下 tall 行放大，成一张灰的
    fn strip(&self, top: usize, tall: usize, ax: &[(usize, Vec<f32>)], h: usize, crisp: bool, ink: &[f32]) -> Result<(usize, usize, Vec<u8>)> {
        let w = ax.len();
        let mut mid = vec![0f32; w * tall];
        let mut row = vec![0f32; self.w];
        for (y, out) in mid.chunks_exact_mut(w).enumerate() {
            for (r, p) in row.iter_mut().zip(&self.p[(top + y) * self.w..]) { *r = ink[*p as usize]; }
            for (o, (a, v)) in out.iter_mut().zip(ax) { *o = v.iter().zip(&row[*a..]).map(|(k, p)| k * p).sum(); }
        }
        let (mut all, mut line) = (Vec::with_capacity(w * h), vec![0f32; w]);
        for (a, v) in axis(tall, h, crisp) {
            line.fill(0.0);
            for (j, k) in v.iter().enumerate() { for (o, m) in line.iter_mut().zip(&mid[(a + j) * w..][..w]) { *o += k * m; } }
            all.extend(line.iter().map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8));
        }
        Ok((w, h, all))
    }
}

fn ask(eye: &OcrEngine, w: usize, h: usize, gray: &[u8]) -> Result<Vec<Vec<(String, windows::Foundation::Rect)>>> {
    let to = DataWriter::new()?;
    to.WriteBytes(gray)?;
    let picture = SoftwareBitmap::CreateCopyFromBuffer(&to.DetachBuffer()?, BitmapPixelFormat::Gray8, w as i32, h as i32)?;
    let mut all = vec![];
    for l in eye.RecognizeAsync(&picture)?.join()?.Lines()? {
        let mut line = vec![];
        for w in l.Words()? { line.push((w.Text()?.to_string_lossy(), w.BoundingRect()?)); }
        all.push(line);
    }
    Ok(all)
}

/// 缩放时，新的每一点由原来的哪几点、各占多少拼成
fn axis(from: usize, to: usize, crisp: bool) -> Vec<(usize, Vec<f32>)> {
    let k = from as f32 / to as f32;
    let s = k.max(1.0);
    let reach = if crisp { 3.0 } else { 2.0 } * s;
    (0..to).map(|i| {
        let c = (i as f32 + 0.5) * k - 0.5;
        let (a, b) = ((c - reach).ceil().max(0.0) as usize, ((c + reach).floor() as usize).min(from - 1));
        let mut v: Vec<f32> = (a..=b).map(|j| weight((j as f32 - c) / s, crisp)).collect();
        let sum: f32 = v.iter().sum();
        for x in &mut v { *x /= sum; }
        (a, v)
    }).collect()
}
fn weight(x: f32, crisp: bool) -> f32 {
    let x = x.abs();
    match crisp {
        true if x < 1e-6 => 1.0,
        true if x < 3.0 => 3.0 * (PI * x).sin() * (PI * x / 3.0).sin() / (PI * x).powi(2),
        false if x < 1.0 => 1.5 * x.powi(3) - 2.5 * x * x + 1.0,
        false if x < 2.0 => -0.5 * x.powi(3) + 2.5 * x * x - 4.0 * x + 2.0,
        _ => 0.0,
    }
}

/// 剪贴板里的图常常没有文件头，补上一个就是平常的 BMP
fn unpacked(d: &[u8]) -> (Cow<'_, [u8]>, Option<GUID>) {
    let bmp = Some(GUID_ContainerFormatBmp);
    if d.starts_with(b"BM") { return (d.into(), bmp); }
    let four = |i: usize| d.get(i..i + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
    let head = four(0);
    if ![40, 108, 124].contains(&head) { return (d.into(), kind(d)); }
    let (bits, packing, used) = (four(12) >> 16, four(16), four(32));
    let colors = if used > 0 || bits > 8 { used.min(256) } else { 1 << bits };
    // 老式的头后面还跟着三个颜色的位置
    let masks = if head == 40 { match packing { 3 => 12, 6 => 16, _ => 0 } } else { 0 };
    let start = 14 + head + masks + colors * 4;
    ([b"BM".as_slice(), &(14 + d.len() as u32).to_le_bytes(), &[0; 4], &start.to_le_bytes(), d].concat().into(), bmp)
}
