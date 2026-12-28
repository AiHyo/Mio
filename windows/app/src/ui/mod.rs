#[cfg(windows)]
pub mod host;
#[cfg(windows)]
mod layout;
pub mod node;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod parts;
pub mod print;
#[cfg(windows)]
pub mod stage;
#[cfg(windows)]
mod tip;

use std::cell::Cell;

use node::Color;

/// 全应用的颜色，照定稿的效果图
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    pub dark: bool,
    pub fg: Color,
    pub fg2: Color,
    pub fg3: Color,
    pub line: Color,
    pub fill: Color,
    pub fill2: Color,
    /// 警示的字
    pub red: Color,
    /// 删除按钮的底
    pub kill: Color,
    pub accent: Color,
    /// 强调色底上的字
    pub on: Color,
    pub ok: Color,
    /// 选中的那一格
    pub raised: Color,
    pub win: Color,
    pub group: Color,
    pub card: Color,
    pub btn: Color,
    /// 浮层自己的底色，盖在系统的毛玻璃上
    pub glass: Color,
    /// 通知卡片盖在毛玻璃上的一层
    pub veil: Color,
    pub ring: Color,
    pub stroke: Color,
    pub stroke2: Color,
    pub knob: Color,
    /// 正在打字的输入框，不透明
    pub paper: Color,
    pub due: Color,
}

const fn black(a: u32) -> Color { Color(a * 255 / 1000 << 24) }
const fn white(a: u32) -> Color { Color((a * 255 / 1000) << 24 | 0xFF_FFFF) }

impl Palette {
    /// accent 是系统的强调色：浅色时用的那个、深色时用的那个
    pub const fn new(dark: bool, accent: (Color, Color)) -> Self {
        if dark {
            Self {
                dark, fg: white(1000), fg2: white(790), fg3: white(500), line: white(85), fill: white(60), fill2: white(100), red: Color::rgb(0xFF99A4), kill: Color::rgb(0xC42B1C), accent: accent.1, on: black(1000), ok: Color::rgb(0x5AD08C),
                raised: Color::rgb(0x454545), win: Color::rgb(0x202020), group: white(50), card: white(55), btn: white(80), glass: Color(0x99282B2E), veil: Color(0xCC2A2D30), ring: black(500), stroke: white(80), stroke2: white(200), knob: white(780), paper: Color::rgb(0x1F1F1F), due: Color::rgb(0xF29A55),
            }
        } else {
            Self {
                dark, fg: black(896), fg2: black(610), fg3: black(400), line: black(80), fill: black(40), fill2: black(75), red: Color::rgb(0xC42B1C), kill: Color::rgb(0xC42B1C), accent: accent.0, on: white(1000), ok: Color::rgb(0x15803D),
                raised: white(1000), win: Color::rgb(0xF3F3F3), group: white(720), card: white(680), btn: white(740), glass: Color(0x80F3F6F8), veil: Color(0xB8F3F6F8), ring: black(130), stroke: black(90), stroke2: black(200), knob: black(600), paper: white(1000), due: Color::rgb(0xF0812F),
            }
        }
    }
    /// 快扣款的卡片：橙色淡淡地混进底色里
    pub fn due_card(self) -> Color { if self.dark { Color(0x38_F29A55) } else { Color(0xC4_FBE4D3) } }
    pub fn due_edge(self) -> Color { self.due.alpha(0.42) }
    /// 能点的字
    pub fn link(self) -> Color { self.accent.mix(self.fg, 0.72) }
    pub fn hot(self) -> Color { self.red.mix(self.fg, if self.dark { 0.66 } else { 0.82 }) }
}

/// Windows 11 默认的强调色
pub const ACCENT: (Color, Color) = (Color::rgb(0x005FB8), Color::rgb(0x60CDFF));

thread_local! { static PALETTE: Cell<Palette> = const { Cell::new(Palette::new(false, ACCENT)) }; }
pub fn palette() -> Palette { PALETTE.get() }
pub fn set_palette(p: Palette) { PALETTE.set(p); }

/// 系统设置里和样子有关的几样
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// 应用用深色
    pub dark: bool,
    /// 任务栏是深色，和应用的深浅是两回事
    pub bar: bool,
    /// 关掉了动画效果
    pub calm: bool,
    /// 开着透明效果，而且显卡撑得起
    pub glass: bool,
    pub accent: (Color, Color),
}
