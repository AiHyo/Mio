//! 拆图的小进程。关在箱子里：没有网，读不到用户的文件，写不了硬盘，也开不了别的程序。就算被坏图片搞乱了，也只能交回来一堆乱像素。
use std::collections::HashSet;
use std::io::Write;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread;

use mio_core::mail::picture::{Answer, Order, Parcel, What};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Console::*;
use windows::core::*;

/// 解开后最多这么多像素；比 HUGE 还多的很占内存，一次只解一张
const LARGEST: f64 = 50_000_000.0;
const HUGE: f64 = 12_000_000.0;
/// 交出去的加起来占这么多内存以后，改成低清的，再翻一倍就不要了
const PLENTY: usize = 40_000_000;

pub fn run() -> std::io::Result<()> {
    let (give, given) = channel::<Parcel>();
    let (given, spent, alone) = (Arc::new(Mutex::new(given)), Arc::new(Mutex::new(0)), Arc::new(Mutex::new(())));
    let hands: Vec<_> = (0..3).map(|_| {
        let (given, spent, alone) = (given.clone(), spent.clone(), alone.clone());
        thread::spawn(move || {
            let Ok(tools) = Tools::new() else { return };
            loop {
                let Ok(p) = given.lock().unwrap().recv() else { return };
                let before = *spent.lock().unwrap();
                let (a, pixels) = tools.draw(&p.data, &p.order, before, &alone).ok().flatten().unwrap_or((Answer::new(p.order.id), vec![]));
                say(&spent, a, &pixels);
            }
        })
    }).collect();
    let tools = Tools::new()?;
    let (mut told, mut from) = (HashSet::new(), super::end(STD_INPUT_HANDLE));
    while let Ok(p) = Parcel::read(&mut *from) {
        match p.what {
            What::Whole => { let _ = give.send(p); }
            What::Head => if !told.contains(&p.order.id) && let Some((w, h)) = tools.open(&p.data).ok().and_then(|f| size(&f)) {
                told.insert(p.order.id);
                let (width, height) = p.order.fit(w, h);
                say(&spent, Answer { width, height, ..Answer::new(p.order.id) }, &[]);
            },
            #[cfg(feature = "rehearse")]
            What::Ask => say(&spent, Answer { tone: escape(&p.order.from), ..Answer::new(p.order.id) }, &[]),
            #[cfg(not(feature = "rehearse"))]
            What::Ask => {}
            What::Lost => say(&spent, Answer::new(p.order.id), &[]),
        }
    }
    drop(give);
    for h in hands { let _ = h.join(); }
    Ok(())
}

fn say(spent: &Mutex<usize>, a: Answer, pixels: &[u8]) {
    let mut spent = spent.lock().unwrap();
    *spent += pixels.len();
    let mut to = super::end(STD_OUTPUT_HANDLE);
    if to.write_all(&a.bytes()).and_then(|()| to.write_all(pixels)).is_err() { std::process::exit(0); }
}

/// 只认这几种，照内容开头认，不听网站说的
fn kind(d: &[u8]) -> Option<GUID> {
    let at = |i: usize, s: &[u8]| d.get(i..i + s.len()) == Some(s);
    Some(if at(0, b"\x89PNG\r\n\x1a\n") { GUID_ContainerFormatPng }
    else if at(0, b"\xff\xd8\xff") { GUID_ContainerFormatJpeg }
    else if at(0, b"GIF8") { GUID_ContainerFormatGif }
    else if at(0, b"RIFF") && at(8, b"WEBP") { GUID_ContainerFormatWebp }
    else if at(4, b"ftyp") && [b"heic", b"heix", b"mif1", b"msf1"].iter().any(|k| at(8, *k)) { GUID_ContainerFormatHeif }
    else { return None })
}

/// 手机拍的常常是横着存的，这里写着要怎么转正
fn turn(f: &IWICBitmapFrameDecode) -> u16 {
    let mut v = PROPVARIANT::default();
    unsafe { f.GetMetadataQueryReader().and_then(|r| r.GetMetadataByName(w!("System.Photo.Orientation"), &mut v)) }.ok().and_then(|()| u16::try_from(&v).ok()).filter(|n| (1..=8).contains(n)).unwrap_or(1)
}
/// 转正以后多宽多高
fn size(f: &IWICBitmapFrameDecode) -> Option<(f64, f64)> {
    let (mut w, mut h) = (0, 0);
    unsafe { f.GetSize(&mut w, &mut h) }.ok()?;
    let (w, h) = (f64::from(w), f64::from(h));
    if w <= 0.0 || h <= 0.0 || w * h > LARGEST { return None; }
    Some(if turn(f) > 4 { (h, w) } else { (w, h) })
}

struct Tools(IWICImagingFactory);
impl Tools {
    fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            Ok(Self(CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?))
        }
    }

    /// 只用系统自带的拆，不用别的软件装上的
    fn open(&self, data: &[u8]) -> Result<IWICBitmapFrameDecode> {
        unsafe {
            let d = self.0.CreateDecoder(&kind(data).ok_or_else(Error::empty)?, &GUID_VendorMicrosoft)?;
            let s = self.0.CreateStream()?;
            s.InitializeFromMemory(data)?;
            d.Initialize(&s, WICDecodeMetadataCacheOnDemand)?;
            d.GetFrame(0)
        }
    }

    fn convert(&self, from: &IWICBitmapSource, to: &GUID) -> Result<IWICBitmapSource> {
        unsafe {
            let c = self.0.CreateFormatConverter()?;
            c.Initialize(from, to, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            c.cast()
        }
    }

    /// 图里带着自己的颜色说明的，换算成屏幕通用的那种
    fn tint(&self, frame: &IWICBitmapFrameDecode, small: &IWICBitmapSource) -> Result<IWICBitmapSource> {
        unsafe {
            let own = [Some(self.0.CreateColorContext()?)];
            let (mut n, mut own) = (0, own);
            frame.GetColorContexts(&mut own, &mut n)?;
            let own = own[0].take().filter(|_| n > 0).ok_or_else(Error::empty)?;
            if own.GetType()? != WICColorContextProfile { return Err(Error::empty()); }
            let usual = self.0.CreateColorContext()?;
            usual.InitializeFromExifColorSpace(1)?;
            let t = self.0.CreateColorTransformer()?;
            t.Initialize(&self.convert(small, &GUID_WICPixelFormat32bppBGRA)?, &own, &usual, &GUID_WICPixelFormat32bppBGRA)?;
            // 对不上的到这一步才知道
            self.0.CreateBitmapFromSource(&t, WICBitmapCacheOnLoad)?.cast()
        }
    }

    fn draw(&self, data: &[u8], o: &Order, spent: usize, alone: &Mutex<()>) -> Result<Option<(Answer, Vec<u8>)>> {
        if spent >= PLENTY * 2 { return Ok(None); }
        let frame = self.open(data)?;
        let Some((w, h)) = size(&frame) else { return Ok(None) };
        // 小得看不见的，多半是来记“打开了”的
        let (fw, fh) = o.fit(w, h);
        if fw <= 2.0 || fh <= 2.0 { return Ok(None); }
        let _one = (w * h > HUGE).then(|| alone.lock().unwrap());
        // 比原图还大就不用了，交给屏幕去放大
        let scale = (if spent < PLENTY { o.scale } else { 1.0 }).min((w / fw).max(h / fh).max(1.0)).min(8000.0 / fw.max(fh));
        let (across, down) = (((fw * scale).round() as u32).max(1), ((fh * scale).round() as u32).max(1));
        let turned = turn(&frame);
        let (aw, ah) = if turned > 4 { (down, across) } else { (across, down) };
        unsafe {
            let info: IWICPixelFormatInfo2 = self.0.CreateComponentInfo(&frame.GetPixelFormat()?)?.cast()?;
            let mut raw: IWICBitmapSource = frame.cast()?;
            // 透明的先把颜色乘上透明度再缩，不然边上会有一圈杂色；调色板的缩不了
            if info.GetNumericRepresentation()? == WICPixelFormatNumericRepresentationIndexed || info.SupportsTransparency()?.as_bool() { raw = self.convert(&raw, &GUID_WICPixelFormat32bppPBGRA)?; }
            let grows = f64::from(aw.max(ah)) > if turned > 4 { h.max(w) } else { w.max(h) };
            let s = self.0.CreateBitmapScaler()?;
            s.Initialize(&raw, aw, ah, if grows { WICBitmapInterpolationModeHighQualityCubic } else { WICBitmapInterpolationModeFant })?;
            let mut small: IWICBitmapSource = s.cast()?;
            // 印刷用的四色图，换算时已经变成屏幕的颜色了
            let printed = info.GetChannelCount()? == 4 && !info.SupportsTransparency()?.as_bool();
            if !printed && let Ok(t) = self.tint(&frame, &small) { small = t; }
            let mut last = self.convert(&small, &GUID_WICPixelFormat32bppPBGRA)?;
            if turned > 1 {
                let r = self.0.CreateBitmapFlipRotator()?;
                let how = [0, 8, 2, 16, 3 | 8, 1, 1 | 8, 3][turned as usize - 1];
                r.Initialize(&self.0.CreateBitmapFromSource(&last, WICBitmapCacheOnLoad)?, WICBitmapTransformOptions(how))?;
                last = r.cast()?;
            }
            let mut pixels = vec![0; across as usize * down as usize * 4];
            last.CopyPixels(std::ptr::null(), across * 4, &mut pixels)?;
            Ok(Some((Answer { id: o.id, width: fw, height: fh, across, down, tone: tone(&pixels) }, pixels)))
        }
    }
}

/// 演练时试试能不能从箱子里出去：读文件、写文件、上网、开程序、碰剪贴板，每样成了记一位。给的是“文件 地址:端口”
#[cfg(feature = "rehearse")]
fn escape(what: &str) -> i32 {
    use windows::Win32::System::DataExchange::*;
    let (file, place) = what.rsplit_once(' ').unwrap_or_default();
    let net = place.parse().is_ok_and(|a| std::net::TcpStream::connect_timeout(&a, std::time::Duration::from_secs(2)).is_ok());
    let paste = unsafe { OpenClipboard(None).is_ok() && GetClipboardData(13).is_ok() };
    let out = [std::fs::read(file).is_ok(), std::fs::write(format!("{file}.new"), "x").is_ok(), net, std::process::Command::new("C:\\Windows\\System32\\whoami.exe").spawn().is_ok(), paste];
    out.iter().enumerate().map(|(i, b)| i32::from(*b) << i).sum()
}

/// 透明的图，看得见的部分平均有多亮。几乎不透明的是 -1
fn tone(p: &[u8]) -> i32 {
    let (mut clear, mut light, mut solid) = (0, 0u64, 0u64);
    // 蓝、绿、红，已经乘过透明度
    for c in p.as_chunks::<4>().0 {
        clear += usize::from(c[3] < 250);
        solid += u64::from(c[3]);
        light += (u64::from(c[0]) * 7 + u64::from(c[1]) * 72 + u64::from(c[2]) * 21) / 100;
    }
    if clear * 200 < p.len() / 4 || solid == 0 { -1 } else { (light * 255 / solid) as i32 }
}
