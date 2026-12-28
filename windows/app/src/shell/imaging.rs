//! 解图片。只用系统自带的解码器，不用别的软件装上的
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::core::*;

/// 解开后最多这么多像素
const LARGEST: f64 = 50_000_000.0;

/// 照内容开头认是哪种图，不听别人说的
pub fn kind(d: &[u8]) -> Option<GUID> {
    let at = |i: usize, s: &[u8]| d.get(i..i + s.len()) == Some(s);
    Some(if at(0, b"\x89PNG\r\n\x1a\n") { GUID_ContainerFormatPng }
    else if at(0, b"\xff\xd8\xff") { GUID_ContainerFormatJpeg }
    else if at(0, b"GIF8") { GUID_ContainerFormatGif }
    else if at(0, b"RIFF") && at(8, b"WEBP") { GUID_ContainerFormatWebp }
    else if at(4, b"ftyp") && [b"heic", b"heix", b"mif1", b"msf1"].iter().any(|k| at(8, *k)) { GUID_ContainerFormatHeif }
    else { return None })
}

/// 手机拍的常常是横着存的，这里写着要怎么转正
pub fn turn(f: &IWICBitmapFrameDecode) -> u16 {
    let mut v = PROPVARIANT::default();
    unsafe { f.GetMetadataQueryReader().and_then(|r| r.GetMetadataByName(w!("System.Photo.Orientation"), &mut v)) }.ok().and_then(|()| u16::try_from(&v).ok()).filter(|n| (1..=8).contains(n)).unwrap_or(1)
}
/// 转正以后多宽多高。太大的返回空
pub fn size(f: &IWICBitmapFrameDecode) -> Option<(f64, f64)> {
    let (mut w, mut h) = (0, 0);
    unsafe { f.GetSize(&mut w, &mut h) }.ok()?;
    let (w, h) = (f64::from(w), f64::from(h));
    if w <= 0.0 || h <= 0.0 || w * h > LARGEST { return None; }
    Some(if turn(f) > 4 { (h, w) } else { (w, h) })
}

pub struct Tools(pub IWICImagingFactory);
impl Tools {
    pub fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            Ok(Self(CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?))
        }
    }

    pub fn open(&self, data: &[u8], kind: Option<GUID>) -> Result<IWICBitmapFrameDecode> {
        unsafe {
            let d = self.0.CreateDecoder(&kind.ok_or_else(Error::empty)?, &GUID_VendorMicrosoft)?;
            let s = self.0.CreateStream()?;
            s.InitializeFromMemory(data)?;
            d.Initialize(&s, WICDecodeMetadataCacheOnDemand)?;
            d.GetFrame(0)
        }
    }

    pub fn convert(&self, from: &IWICBitmapSource, to: &GUID) -> Result<IWICBitmapSource> {
        unsafe {
            let c = self.0.CreateFormatConverter()?;
            c.Initialize(from, to, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            c.cast()
        }
    }

    /// 照 turn 说的转正
    pub fn upright(&self, from: IWICBitmapSource, turned: u16) -> Result<IWICBitmapSource> {
        if turned < 2 { return Ok(from); }
        unsafe {
            let r = self.0.CreateBitmapFlipRotator()?;
            let how = [0, 8, 2, 16, 3 | 8, 1, 1 | 8, 3][turned as usize - 1];
            r.Initialize(&self.0.CreateBitmapFromSource(&from, WICBitmapCacheOnLoad)?, WICBitmapTransformOptions(how))?;
            r.cast()
        }
    }
}
