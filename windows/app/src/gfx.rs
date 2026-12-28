//! 画笔。用软件渲染：显卡厂商的驱动动辄几十 MB，这里只画几行字，不值得载入。
//! 打开第一个窗口时才准备，最后一个窗口关掉就全部还回去。
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::{Rc, Weak};

use mio_core::language::Lang;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Composition::{CompositionDrawingSurface, CompositionGraphicsDevice, Compositor};
use windows::Win32::Foundation::{HMODULE, POINT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::*;
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2};

use crate::art::svg;
use crate::ui::node::{Align, Color, Rect, Rich, Text};
use crate::ui::palette;
use crate::ui::print::Print;

pub struct Gfx {
    pub compositor: Compositor,
    pub graphics: CompositionGraphicsDevice,
    pub factory: ID2D1Factory1,
    pub round: ID2D1StrokeStyle,
    dash: ID2D1StrokeStyle,
    d2d: ID2D1Device,
    dwrite: IDWriteFactory,
    texts: RefCell<HashMap<(TextKey, u32), Rc<Block>>>,
    /// 能选中的那种字：每段多大都记着，排好的版只留最近用过的
    shapes: RefCell<HashMap<u64, Rc<Shape>>>,
    layouts: RefCell<HashMap<u64, IDWriteTextLayout>>,
    paths: RefCell<HashMap<usize, ID2D1PathGeometry>>,
}

#[derive(PartialEq, Eq, Hash)]
struct TextKey {
    words: Rc<str>,
    size: u32,
    weight: u16,
    lines: u32,
    align: u8,
    display: bool,
    height: u32,
}

pub struct Block {
    layout: IDWriteTextLayout,
    w: f32,
    h: f32,
}

/// 一段能选中的字排出来多大，里面的链接各占哪几块
pub struct Shape {
    pub w: f32,
    pub h: f32,
    pub spots: Vec<Vec<Rect>>,
}

thread_local! { static NOW: RefCell<Weak<Gfx>> = const { RefCell::new(Weak::new()) }; }

/// 要画的一样东西。前后两次一样，就不用重画
#[derive(Clone, PartialEq, Debug)]
pub enum Paint {
    /// 从上到下由 color 渐变到 to，两个一样就是纯色
    Fill { at: Rect, radius: f32, color: Color, to: Color },
    /// 从左上渐变到右下，再在右上角加两圈光
    Slant { at: Rect, radius: f32, color: Color, to: Color, halo: f32 },
    Ring { at: Rect, radius: f32, color: Color, width: f32, dashed: bool },
    /// 中间亮、两边淡出去的一道光
    Beam { at: Rect, color: Color },
    /// 圆角框底边的一道线
    Under { at: Rect, radius: f32, color: Color, width: f32 },
    Words { at: Rect, text: Text },
    Prose { at: Rect, rich: Rich },
    Path { at: Rect, path: &'static str, canvas: f32, origin: (f32, f32), color: Color, line: f32 },
}

impl Paint {
    pub fn at(&self) -> &Rect {
        match self {
            Self::Fill { at, .. } | Self::Slant { at, .. } | Self::Ring { at, .. } | Self::Beam { at, .. } | Self::Under { at, .. } | Self::Words { at, .. } | Self::Prose { at, .. } | Self::Path { at, .. } => at,
        }
    }
}

impl Gfx {
    pub fn shared() -> Result<Rc<Self>> {
        if let Some(g) = NOW.with_borrow(Weak::upgrade) { return Ok(g); }
        let g = Rc::new(Self::new()?);
        NOW.set(Rc::downgrade(&g));
        Ok(g)
    }

    fn new() -> Result<Self> {
        unsafe {
            let mut d3d = None;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&d3d.unwrap().cast::<IDXGIDevice>()?)?;
            let compositor = Compositor::new()?;
            let graphics = compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&d2d)?;
            let caps = D2D1_CAP_STYLE_ROUND;
            let round = D2D1_STROKE_STYLE_PROPERTIES { startCap: caps, endCap: caps, dashCap: caps, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default() };
            Ok(Self { compositor, graphics, round: (*factory).CreateStrokeStyle(&round, None)?, dash: (*factory).CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { dashStyle: D2D1_DASH_STYLE_CUSTOM, dashCap: D2D1_CAP_STYLE_FLAT, ..round }, Some(&[3.0, 2.0]))?, factory, d2d, dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?, texts: RefCell::default(), shapes: RefCell::default(), layouts: RefCell::default(), paths: RefCell::default() })
        }
    }

    /// 界面换了语言，字形跟着换
    pub fn forget_texts(&self) {
        self.texts.borrow_mut().clear();
        self.shapes.borrow_mut().clear();
        self.layouts.borrow_mut().clear();
    }

    fn block(&self, t: &Text, width: f32) -> Rc<Block> {
        let width = if width.is_finite() { width.ceil() } else { 1e5 };
        let key = (TextKey { words: t.words.clone(), size: t.size.to_bits(), weight: t.weight, lines: t.lines, align: t.align as u8, display: t.display, height: t.height.to_bits() }, width as u32);
        let mut texts = self.texts.borrow_mut();
        if texts.len() > 800 { texts.clear(); }
        texts.entry(key).or_insert_with(|| Rc::new(self.lay(t, width).unwrap())).clone()
    }

    fn lay(&self, t: &Text, width: f32) -> Result<Block> {
        let family = if t.display { w!("Segoe UI Variable Display") } else { w!("Segoe UI Variable Text") };
        unsafe {
            let format = self.format(family, t.weight, t.size, t.height, t.align, t.lines == 1)?;
            let words: Vec<u16> = t.words.encode_utf16().collect();
            let high = if t.lines == 0 { 1e5 } else { t.height * t.lines as f32 + 1.0 };
            let layout = self.dwrite.CreateTextLayout(&words, &format, width, high)?;
            if t.lines > 0 { self.trim(&layout, &format)?; }
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let lines = if t.lines == 0 { m.lineCount } else { m.lineCount.min(t.lines) };
            Ok(Block { layout, w: m.widthIncludingTrailingWhitespace.min(width).ceil(), h: t.height * lines.max(1) as f32 })
        }
    }

    fn trim(&self, layout: &IDWriteTextLayout, format: &IDWriteTextFormat) -> Result<()> {
        unsafe {
            let dots = self.dwrite.CreateEllipsisTrimmingSign(format)?;
            layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)
        }
    }

    fn format(&self, family: PCWSTR, weight: u16, size: f32, height: f32, align: Align, single: bool) -> Result<IDWriteTextFormat> {
        let locale = match Lang::now() {
            Lang::ZhHans => w!("zh-CN"),
            Lang::ZhHant => w!("zh-TW"),
            Lang::Ja => w!("ja-JP"),
            Lang::EnUs | Lang::EnGb => w!("en-US"),
        };
        unsafe {
            let format = self.dwrite.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT(i32::from(weight)), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, locale)?;
            // 每行一样高，夹着中文也不会忽高忽低
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, height, (height - size * 1.33) / 2.0 + size * 1.079)?;
            format.SetTextAlignment(match align {
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            })?;
            format.SetWordWrapping(if single { DWRITE_WORD_WRAPPING_NO_WRAP } else { DWRITE_WORD_WRAPPING_EMERGENCY_BREAK })?;
            Ok(format)
        }
    }

    // ---- 能选中的字 ----

    fn name(r: &Rich, width: f32) -> u64 {
        let mut h = DefaultHasher::new();
        for s in &r.spans { (&s.words, s.size.to_bits(), s.weight, s.mono).hash(&mut h); }
        (r.height.to_bits(), r.lines, r.align as u8, width.to_bits()).hash(&mut h);
        h.finish()
    }
    fn wide(width: f32) -> f32 { if width.is_finite() { width.ceil() } else { 1e5 } }

    fn layout(&self, r: &Rich, width: f32) -> Result<IDWriteTextLayout> {
        let name = Self::name(r, width);
        let mut all = self.layouts.borrow_mut();
        if let Some(l) = all.get(&name) { return Ok(l.clone()); }
        if all.len() > 80 { all.clear(); }
        let words: Vec<u16> = r.spans.iter().flat_map(|s| s.words.encode_utf16()).collect();
        let size = r.spans.first().map_or(14.0, |s| s.size);
        unsafe {
            let format = self.format(w!("Segoe UI Variable Text"), 400, size, r.height, r.align, r.lines == 1)?;
            let high = if r.lines == 0 { 1e6 } else { r.height * r.lines as f32 + 1.0 };
            let layout = self.dwrite.CreateTextLayout(&words, &format, width, high)?;
            if r.lines > 0 { self.trim(&layout, &format)?; }
            for (s, at) in ranges(r) {
                if s.weight != 400 { layout.SetFontWeight(DWRITE_FONT_WEIGHT(i32::from(s.weight)), at)?; }
                if s.size != size { layout.SetFontSize(s.size, at)?; }
                if s.mono { layout.SetFontFamilyName(w!("Cascadia Mono"), at)?; }
            }
            all.insert(name, layout.clone());
            Ok(layout)
        }
    }

    /// 排出来多大。links 是里面的链接各占第几个到第几个
    pub fn prose(&self, r: &Rich, links: &[(u32, u32)], width: f32) -> Rc<Shape> {
        let width = Self::wide(width);
        let mut h = DefaultHasher::new();
        (Self::name(r, width), links).hash(&mut h);
        let name = h.finish();
        if let Some(s) = self.shapes.borrow().get(&name) { return s.clone(); }
        let layout = self.layout(r, width).unwrap();
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = unsafe { layout.GetMetrics(&mut m) };
        let lines = if r.lines == 0 { m.lineCount } else { m.lineCount.min(r.lines) };
        let new = Rc::new(Shape { w: m.widthIncludingTrailingWhitespace.min(width).ceil(), h: r.height * lines.max(1) as f32, spots: links.iter().map(|(from, to)| boxes(&layout, *from, *to)).collect() });
        let mut all = self.shapes.borrow_mut();
        if all.len() > 2000 { all.clear(); }
        all.insert(name, new.clone());
        new
    }

    /// 这一点在第几个字上，落在外面的按最近的那个。near 是点在后半边的，算下一个字的前面
    pub fn point(&self, r: &Rich, width: f32, (x, y): (f32, f32), near: bool) -> u32 {
        let (mut after, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        let Ok(layout) = self.layout(r, Self::wide(width)) else { return 0 };
        if unsafe { layout.HitTestPoint(x, y, &mut after, &mut inside, &mut m) }.is_err() { return 0; }
        m.textPosition + if near && after.as_bool() { m.length } else { 0 }
    }

    /// 取来的图第一次露面：像素交给显示用的那一层，自己那份放掉
    pub fn print(&self, p: &Print) -> Result<CompositionDrawingSurface> {
        if let Some(f) = &*p.face.borrow() { return Ok(f.clone()); }
        let face = self.surface(p.across as i32, p.down as i32)?;
        let pixels = p.pixels.take();
        self.draw(&face, None, 1.0, (0.0, 0.0), |ctx| unsafe {
            let how = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
            let b = (**ctx).CreateBitmap(D2D_SIZE_U { width: p.across, height: p.down }, Some(pixels.as_ptr().cast()), p.across * 4, &how)?;
            (**ctx).DrawBitmap(&b, None, 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None);
            Ok(())
        })?;
        p.face.replace(Some(face.clone()));
        Ok(face)
    }

    pub fn measure(&self, t: &Text, width: f32) -> (f32, f32) {
        let b = self.block(t, width);
        (b.w, b.h)
    }

    /// SVG 路径变成的形状。路径都是写死在程序里的，按地址记住就行
    pub fn path(&self, d: &'static str) -> ID2D1PathGeometry {
        self.paths.borrow_mut().entry(d.as_ptr() as usize).or_insert_with(|| self.shape(&svg::parse(d)).unwrap()).clone()
    }

    pub fn shape(&self, steps: &[svg::Step]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let sink = g.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            let mut open = false;
            let v = |p: (f32, f32)| Vector2 { x: p.0, y: p.1 };
            for s in steps {
                match *s {
                    svg::Step::Move(p) => {
                        if open { sink.EndFigure(D2D1_FIGURE_END_OPEN); }
                        sink.BeginFigure(v(p), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    svg::Step::Line(p) => sink.AddLine(v(p)),
                    svg::Step::Curve(a, b, p) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(a), point2: v(b), point3: v(p) }),
                    svg::Step::Close => {
                        if open { sink.EndFigure(D2D1_FIGURE_END_CLOSED); }
                        open = false;
                    }
                }
            }
            if open { sink.EndFigure(D2D1_FIGURE_END_OPEN); }
            sink.Close()?;
            Ok(g.into())
        }
    }

    /// 圆头的线，空 skip、画 long，都按线宽的几倍算
    pub fn dashed(&self, skip: f32, long: f32) -> Result<ID2D1StrokeStyle> {
        let caps = D2D1_CAP_STYLE_ROUND;
        let p = D2D1_STROKE_STYLE_PROPERTIES { startCap: caps, endCap: caps, dashCap: caps, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: -skip };
        unsafe { (*self.factory).CreateStrokeStyle(&p, Some(&[long, 1e5])) }
    }

    pub fn surface(&self, w: i32, h: i32) -> Result<CompositionDrawingSurface> {
        let size = windows::Foundation::Size { Width: w as f32, Height: h as f32 };
        self.graphics.CreateDrawingSurface(size, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)
    }

    /// 在一块画布上从头画。画的时候坐标是没放大的，原点在 (dx, dy)
    pub fn draw(&self, to: &CompositionDrawingSurface, size: Option<(i32, i32)>, scale: f32, (dx, dy): (f32, f32), act: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<()> {
        unsafe {
            let to: ICompositionDrawingSurfaceInterop = to.cast()?;
            if let Some((cx, cy)) = size { to.Resize(SIZE { cx, cy })?; }
            let mut at = POINT::default();
            let ctx: ID2D1DeviceContext = to.BeginDraw(None, &mut at)?;
            ctx.Clear(Some(&D2D1_COLOR_F::default()));
            ctx.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: at.x as f32 + dx * scale, m32: at.y as f32 + dy * scale });
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let done = act(&ctx);
            to.EndDraw()?;
            done
        }
    }

    pub fn paint(&self, ctx: &ID2D1DeviceContext, all: &[Paint], scale: f32) -> Result<()> {
        for p in all {
            match p {
                Paint::Fill { at, radius, color, to } if color == to => unsafe { ctx.FillRoundedRectangle(&rounded(*at, *radius), &brush(ctx, *color)?) },
                Paint::Fill { at, radius, color, to } => unsafe { ctx.FillRoundedRectangle(&rounded(*at, *radius), &gradient(ctx, (*color, *to), (at.x, at.y), (at.x, at.y + at.h))?) },
                Paint::Slant { at, radius, color, to, halo } => unsafe {
                    let shape = self.factory.CreateRoundedRectangleGeometry(&rounded(*at, *radius))?;
                    ctx.FillGeometry(&shape, &gradient(ctx, (*color, *to), (at.x, at.y), (at.x + at.w, at.y + at.h))?, None);
                    for i in 0..if *halo > 0.0 { 2 } else { 0 } {
                        let (i, light) = (i as f32, Color(0x12FF_FFFF));
                        let ring = D2D1_ELLIPSE { point: Vector2 { x: at.x + at.w / 2.0 + (92.0 + 12.0 * i) * halo, y: at.y + at.h / 2.0 - (86.0 + 6.0 * i) * halo }, radiusX: (130.0 - 35.0 * i) * halo, radiusY: (130.0 - 35.0 * i) * halo };
                        let (part, ring) = (self.factory.CreatePathGeometry()?, self.factory.CreateEllipseGeometry(&ring)?);
                        let sink = part.Open()?;
                        ring.CombineWithGeometry(&shape, D2D1_COMBINE_MODE_INTERSECT, None, 0.1, &sink)?;
                        sink.Close()?;
                        ctx.FillGeometry(&part, &brush(ctx, light)?, None);
                    }
                },
                // 线的中心往里收半个线宽，正好描在边上
                Paint::Ring { at, radius, color, width, dashed } => {
                    let width = (width * scale).round().max(1.0) / scale;
                    let r = Rect::new(at.x + width / 2.0, at.y + width / 2.0, at.w - width, at.h - width);
                    unsafe { ctx.DrawRoundedRectangle(&rounded(r, (radius - width / 2.0).max(0.0)), &brush(ctx, *color)?, width, dashed.then_some(&self.dash)) }
                }
                Paint::Beam { at, color } => for (x, from, to) in [(at.x, color.alpha(0.0), *color), (at.x + at.w / 2.0, *color, color.alpha(0.0))] {
                    let half = Rect::new(x, at.y, at.w / 2.0, at.h);
                    unsafe { ctx.FillRoundedRectangle(&rounded(half, 0.0), &gradient(ctx, (from, to), (x, 0.0), (x + half.w, 0.0))?) };
                },
                Paint::Under { at, radius, color, width } => unsafe {
                    let clip = D2D_RECT_F { left: at.x, top: at.y + at.h - width.max(*radius), right: at.x + at.w, bottom: at.y + at.h };
                    ctx.PushAxisAlignedClip(&D2D_RECT_F { top: at.y + at.h - width, ..clip }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    ctx.FillRoundedRectangle(&rounded(*at, *radius), &brush(ctx, *color)?);
                    ctx.PopAxisAlignedClip();
                },
                Paint::Words { at, text } => unsafe {
                    let b = self.block(text, at.w);
                    let y = at.y + (at.h - b.h) / 2.0;
                    ctx.DrawTextLayout(Vector2 { x: at.x, y }, &b.layout, &brush(ctx, text.color)?, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                },
                Paint::Prose { at, rich } => unsafe {
                    let layout = self.layout(rich, Self::wide(at.w))?;
                    let (from, to) = rich.picked;
                    if from < to {
                        let ink = brush(ctx, palette().accent.alpha(0.3))?;
                        for r in boxes(&layout, from, to) { ctx.FillRectangle(&D2D_RECT_F { left: at.x + r.x, top: at.y + r.y, right: at.x + r.x + r.w, bottom: at.y + r.y + r.h }, &ink); }
                    }
                    let base = rich.spans.first().map_or(Color::CLEAR, |s| s.color);
                    for (s, at) in ranges(rich) { if s.color != base { layout.SetDrawingEffect(&brush(ctx, s.color)?, at)?; } }
                    ctx.DrawTextLayout(Vector2 { x: at.x, y: at.y }, &layout, &brush(ctx, base)?, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                    // 画笔是这块画布的，不能留给下一次
                    layout.SetDrawingEffect(None, DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX })?;
                },
                Paint::Path { at, path, canvas, origin, color, line } => unsafe {
                    let mut old = Matrix3x2::default();
                    ctx.GetTransform(&mut old);
                    let k = at.w / canvas;
                    ctx.SetTransform(&(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: at.x - origin.0 * k, m32: at.y - origin.1 * k } * old));
                    let (g, ink) = (self.path(path), brush(ctx, *color)?);
                    if *line > 0.0 { ctx.DrawGeometry(&g, &ink, *line, &self.round); } else { ctx.FillGeometry(&g, &ink, None); }
                    ctx.SetTransform(&old);
                },
            }
        }
        Ok(())
    }
}

impl Drop for Gfx {
    fn drop(&mut self) {
        let _ = self.graphics.Close();
        let _ = self.compositor.Close();
        unsafe { self.d2d.ClearResources(0) };
    }
}

/// 每一截各占第几个到第几个
fn ranges(r: &Rich) -> impl Iterator<Item = (&crate::ui::node::Span, DWRITE_TEXT_RANGE)> {
    let mut from = 0;
    r.spans.iter().map(move |s| {
        let at = DWRITE_TEXT_RANGE { startPosition: from, length: s.words.encode_utf16().count() as u32 };
        from += at.length;
        (s, at)
    })
}
/// 从第几个到第几个，在版面上占哪几块
fn boxes(layout: &IDWriteTextLayout, from: u32, to: u32) -> Vec<Rect> {
    let (mut all, mut n) = (vec![DWRITE_HIT_TEST_METRICS::default(); 4], 0);
    let ask = |all: &mut Vec<_>, n: &mut u32| unsafe { layout.HitTestTextRange(from, to - from, 0.0, 0.0, Some(all), n) };
    if ask(&mut all, &mut n).is_err() {
        all.resize(n as usize, DWRITE_HIT_TEST_METRICS::default());
        if ask(&mut all, &mut n).is_err() { return vec![]; }
    }
    all[..n as usize].iter().map(|m| Rect::new(m.left, m.top, m.width, m.height)).collect()
}

fn gradient(ctx: &ID2D1DeviceContext, (from, to): (Color, Color), a: (f32, f32), b: (f32, f32)) -> Result<ID2D1LinearGradientBrush> {
    let stops = [(0.0, from), (1.0, to)].map(|(position, c)| D2D1_GRADIENT_STOP { position, color: float(c) });
    let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: a.0, y: a.1 }, endPoint: Vector2 { x: b.0, y: b.1 } };
    unsafe { ctx.CreateLinearGradientBrush(&line, None, &(**ctx).CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?) }
}
fn float(c: Color) -> D2D1_COLOR_F { D2D1_COLOR_F { r: c.channel(16), g: c.channel(8), b: c.channel(0), a: c.a() } }
pub fn brush(ctx: &ID2D1DeviceContext, c: Color) -> Result<ID2D1SolidColorBrush> { unsafe { ctx.CreateSolidColorBrush(&float(c), None) } }

fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT { D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }, radiusX: radius, radiusY: radius } }
