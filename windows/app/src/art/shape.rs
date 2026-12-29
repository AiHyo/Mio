//! 小猫的形状和毛色，和 Mac 版是同一只。面板里的猫、卡片边上的爪子、托盘图标都从这里拿。
//! 身子画在 140×116 的画布上，中线 x = 64，脚踩在 y = 112。头和脸以头的正中为原点。
use std::rc::Rc;

use mio_core::database::Coat;

use super::motion::Blend;
use super::svg::{self, Point, Step};
use crate::ui::node::Color;

pub type Shape = Rc<[Step]>;

impl Blend for Shape {
    fn blend(&self, to: &Self, k: f32) -> Self {
        let p = |a: Point, b: Point| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
        self.iter()
            .zip(to.iter())
            .map(|(a, b)| match (*a, *b) {
                (Step::Move(a), Step::Move(b)) => Step::Move(p(a, b)),
                (Step::Line(a), Step::Line(b)) => Step::Line(p(a, b)),
                (Step::Curve(a, b, c), Step::Curve(x, y, z)) => Step::Curve(p(a, x), p(b, y), p(c, z)),
                (_, b) => b,
            })
            .collect()
    }
}

pub fn shape(d: &str) -> Shape { svg::parse(d).into() }

pub const LINE: f32 = 3.0;

// ---- 头 ----

/// 从正下方起，顺时针绕一圈回来，所以可以只描其中一段，把下巴空出来
pub const SKULL: &str = "M0 33.4C-24.96 33.4 -45.2 18.45 -45.2 0C-45.2 -20.77 -24.96 -37.6 0 -37.6C24.96 -37.6 45.2 -20.77 45.2 0C45.2 18.45 24.96 33.4 0 33.4Z";
/// 头的毛色，往里收半条线
pub const SCALP: &str = "M0 32C-24.2 32 -43.8 17.7 -43.8 0C-43.8 -20 -24.2 -36.2 0 -36.2C24.2 -36.2 43.8 -20 43.8 0C43.8 17.7 24.2 32 0 32Z";
/// 头下半圈的线，垫在身子后面
pub const CHIN: &str = "M45.2 0C45.2 18.45 24.96 33.4 0 33.4C-24.96 33.4 -45.2 18.45 -45.2 0";
pub const EAR: &str = "M-40.4 -15.1C-41.8 -22.2 -41.2 -30 -39.2 -34.9C-36.9 -40.8 -33.9 -44.6 -28.8 -44.6C-22.3 -44.6 -15.4 -40.2 -10.9 -35.4";
pub const DROOP: &str = "M-34.6 -10.6C-38.6 -7.6 -44.6 -6.6 -48 -10C-52.4 -14.4 -50.4 -21.8 -44 -27C-34 -35.2 -24 -41 -10.9 -35.4";
pub const INNER: &str = "M-35.6 -19.6C-36.9 -26 -36 -33.6 -32.4 -37.3C-29.8 -39.9 -24.6 -37.7 -20.6 -34.3C-26.6 -31.2 -31.8 -26.2 -35.6 -19.6Z";
pub const MUZZLE: &str = "M0 3.4C9.4 3.4 17.4 8.4 17.4 16.4C17.4 23.4 9.6 27.6 0 27.6C-9.6 27.6 -17.4 23.4 -17.4 16.4C-17.4 8.4 -9.4 3.4 0 3.4Z";
pub const NOSE: &str = "M-2.6 7.2C-2.6 6.2 -1.3 5.9 0 5.9C1.3 5.9 2.6 6.2 2.6 7.2C2.6 8.5 1.3 9.5 0 9.5C-1.3 9.5 -2.6 8.5 -2.6 7.2Z";
pub const BLUSH: &str = "M-32.7 11.5a4.8 3.2 0 1 0 9.6 0a4.8 3.2 0 1 0 -9.6 0ZM23.1 11.5a4.8 3.2 0 1 0 9.6 0a4.8 3.2 0 1 0 -9.6 0Z";
pub const BROWS: &str = "M-14.8 -5.6Q-18.2 -4.9 -20.8 -3.2M14.8 -5.6Q18.2 -4.9 20.8 -3.2";

pub const CALM: &str = "M-6.5 11.1C-5.3 13.9 -1.6 13.9 0 11.2C1.6 13.9 5.3 13.9 6.5 11.1";
pub const BITE: &str = "M-6.5 10.6C-5.3 13.4 -1.6 13.4 0 10.7C1.6 13.4 5.3 13.4 6.5 10.6";
pub const LAUGH: &str = "M-7.6 10.2C-6 12.7 -2 12.7 0 9.8C2 12.7 6 12.7 7.6 10.2";
pub const FROWN: &str = "M-4 14.4C-2.8 12.6 -1.4 11.8 0 11.8C1.4 11.8 2.8 12.6 4 14.4";
pub const JAW: &str = "M-6 11.4C-6 17.4 -3.4 21 0 21C3.4 21 6 17.4 6 11.4";
pub const TONGUE: &str = "M-6 11.4C-6 17.4 -3.4 21 0 21C3.4 21 6 17.4 6 11.4L0 10.4Z";

/// 闭着的眼，中间是弯的
pub const LID_FLAT: &str = "M-5.4 4.4Q0 4.4 5.4 4.4";
pub const LID_SMILE: &str = "M-5.9 2.8Q0 -4 5.9 2.8";
pub const LID_DOZE: &str = "M-5.4 3.6Q0 9.2 5.4 3.6";

// ---- 身子 ----

// 每半边一列数字，是离中线多远、有多高：从头底下起，出脖子，过腰，到地面。藏在头底下的那一段，是给头弹起来时露出来用的。
// 往一边靠时，一侧抬高、一侧压低
const SIT: [f32; 20] = [22.1, 68.0, 24.1, 70.7, 26.1, 73.3, 28.1, 76.0, 32.5, 82.0, 35.2, 89.0, 35.2, 95.6, 35.2, 104.6, 29.0, 110.0, 14.5, 110.0];
const LOW: [f32; 20] = [22.8, 70.8, 24.8, 73.4, 26.8, 76.0, 28.8, 78.6, 33.0, 84.0, 35.8, 90.0, 35.8, 96.2, 35.8, 104.8, 29.4, 110.0, 14.5, 110.0];
const RAISED: [f32; 20] = [26.7, 60.4, 27.9, 63.5, 29.1, 66.5, 30.3, 69.6, 33.2, 77.0, 33.8, 86.0, 32.6, 92.4, 31.0, 102.6, 25.0, 110.0, 14.5, 110.0];
const PRESSED: [f32; 20] = [25.6, 71.2, 27.8, 73.7, 30.0, 76.3, 32.2, 78.8, 35.8, 83.0, 37.8, 88.0, 37.8, 94.2, 37.8, 104.4, 31.0, 110.0, 14.5, 110.0];
// 趴在卡片后面时直着身子，停下来正好藏在爪子后面
const UPRIGHT: [f32; 20] = [22.1, 68.0, 24.1, 70.7, 26.1, 73.3, 28.1, 76.0, 28.1, 82.0, 27.6, 89.0, 27.6, 95.6, 27.6, 104.6, 25.0, 110.0, 14.5, 110.0];
// 接着描一条腿再回来，然后是爪子
const LEG: [f32; 18] = [16.85, 107.7, 18.0, 103.7, 18.0, 98.6, 18.0, 107.0, 15.0, 112.0, 9.0, 112.0, 3.4, 112.0, 0.0, 109.6, 0.0, 105.0];
const REST: [f32; 26] = [84.0, 104.0, 86.0, 110.0, 91.0, 110.0, 94.0, 110.0, 105.0, 110.0, 112.8, 104.0, 112.8, 95.0, 112.8, 88.6, 108.8, 83.5, 103.4, 83.5, 99.0, 83.5, 94.0, 88.0, 91.0, 95.0];
const ASIDE: [f32; 26] = [84.0, 104.0, 88.0, 110.0, 94.0, 110.0, 98.0, 110.0, 110.0, 110.0, 118.6, 103.4, 118.6, 94.0, 118.6, 87.4, 114.4, 82.8, 109.0, 82.8, 104.0, 82.8, 98.0, 87.0, 95.0, 94.0];
// 蜷着睡：前半截藏在头和爪子后面
const NAP: [f32; 86] = [
    40.0, 60.0, 39.0, 66.0, 38.0, 72.0, 37.0, 78.0, 36.0, 84.0, 35.0, 88.0, 35.0, 92.0, 35.0, 100.0, 40.0, 107.0, 47.0, 107.0, 49.0, 107.0, 51.0, 107.0, 53.0, 107.0, 55.0, 107.0, 57.0, 107.0, 59.0, 107.0, 61.0, 107.0, 63.0, 107.0, 65.0, 107.0, 66.5, 107.0, 68.0, 107.0, 69.5, 107.0, 69.5, 107.0, 69.5, 107.0, 69.5, 107.0,
    72.0, 107.0, 74.0, 107.0, 77.0, 107.0, 79.0, 107.0, 81.0, 107.0, 83.0, 107.4, 85.0, 107.8, 88.0, 110.6, 91.0, 110.8, 108.0, 111.0, 122.6, 101.0, 122.6, 83.6, 122.6, 63.0, 109.0, 44.6, 87.0, 42.4, 84.6, 42.2, 82.0, 42.6, 80.0, 43.0,
];
pub const TAIL_UP: &str = "M84 104C86 110 91 110 94 110C106.6 110 115.6 102 115.6 90.6C115.6 82.4 111 77 105.4 77C100 77 95 83 92 92";

/// 身子。每个姿势的段数都一样，中间才能平滑地变
#[derive(Clone)]
pub struct Torso {
    pub fill: Shape,
    pub line: Shape,
}
impl Torso {
    fn new(n: &[f32]) -> Self {
        // 线在腿根和爪缝拐回头的地方断开，分四笔画，不然原路折返的线会描出刺来
        let line = [(0, 4), (4, 7), (8, 10), (10, 14)].iter().flat_map(|(a, b)| curve(&n[a * 6..b * 6 + 2]).to_vec()).collect();
        Self { fill: curve(n), line }
    }
}

pub fn seated() -> Torso { torso(&SIT, &SIT) }
pub fn perched() -> Torso { torso(&UPRIGHT, &UPRIGHT) }
pub fn slumped() -> Torso { torso(&LOW, &LOW) }
pub fn loaf() -> Torso { Torso::new(&NAP) }
pub fn tail() -> Shape { curve(&REST) }

/// 往 side 那边靠过去几成，1 是右，-1 是左
pub fn leaning(side: f32, amount: f32) -> (Torso, Shape) {
    let (up, down) = (mix(&SIT, &RAISED, amount), mix(&SIT, &PRESSED, amount));
    if side > 0.0 { (torso(&up, &down), curve(&mix(&REST, &ASIDE, amount))) } else { (torso(&down, &up), tail()) }
}

fn mix(a: &[f32], b: &[f32], k: f32) -> Vec<f32> { a.iter().zip(b).map(|(a, b)| a + (b - a) * k).collect() }

fn curve(n: &[f32]) -> Shape {
    let start = Step::Move((n[0], n[1]));
    std::iter::once(start).chain(n[2..].chunks_exact(6).map(|c| Step::Curve((c[0], c[1]), (c[2], c[3]), (c[4], c[5])))).collect()
}

/// 从左边脖子到右边脖子，中间上去下来是爪缝，右半边倒着走
fn torso(left: &[f32], right: &[f32]) -> Torso {
    let half = |s: &[f32], side: f32| -> Vec<Point> { s.iter().chain(&LEG).copied().collect::<Vec<_>>().chunks_exact(2).map(|p| (64.0 + side * p[0], p[1])).collect() };
    let crease = [102.6, 100.2, 97.8, 100.2, 102.6].map(|y| (64.0, y));
    let all = half(left, -1.0).into_iter().chain(crease).chain(half(right, 1.0).into_iter().rev());
    Torso::new(&all.flat_map(|p| [p.0, p.1]).collect::<Vec<_>>())
}

/// 睡觉时绕到身前的尾巴。最前面一小段是毛色的边，不描线
pub const WRAP: &str = "M122.6 83.6C119.6 79.6 112.4 78.4 108.4 82.6C104 89.4 98.6 91.4 90.6 92.8C79.6 94.7 72.4 99 72.4 105C72.4 110 78 112 87 112C108.4 112 122.6 101.6 122.6 83.6";
pub const UNWRAPPED: &str = "M122.6 83.6C122.6 86.4 122.2 89.6 121.6 92C121.4 94 121 95.6 120.2 97.4C119.4 99.4 118.6 100.6 117.6 101.8C116.8 102.8 116.4 103 116 103.4C119.6 100 122.6 93.6 122.6 83.6";
pub const MITTS: &str = "M30.4 106C30.4 102 35.2 99.4 41.1 99.4C47 99.4 51.8 102 51.8 106C51.8 110.6 47.4 112 41.1 112C34.8 112 30.4 110.6 30.4 106ZM51.8 106C51.8 102 56.6 99.4 62.5 99.4C68.4 99.4 73.2 102 73.2 106C73.2 110.6 68.8 112 62.5 112C56.2 112 51.8 110.6 51.8 106Z";
pub const LETTER: &str = "M-13.6 14.8H13.6A3.4 3.4 0 0 1 17 18.2V33.4A3.4 3.4 0 0 1 13.6 36.8H-13.6A3.4 3.4 0 0 1 -17 33.4V18.2A3.4 3.4 0 0 1 -13.6 14.8Z";
pub const FOLD: &str = "M-15.6 17.2L-1.6 26Q0 27 1.6 26L15.6 17.2";

/// 搭在卡片边上的一只爪子，边从正中穿过
pub const PAW: &str = "M-9.6 1C-9.6 -4.6 -5 -7.4 0 -7.4C5 -7.4 9.6 -4.6 9.6 1C9.6 5 5.4 6.6 0 6.6C-5.4 6.6 -9.6 5 -9.6 1Z";
pub const HEART: &str = "M0 6.4C-4.4 3.6 -7 .8 -7 -2.2C-7 -4.6 -5.2 -6 -3.4 -6C-1.8 -6 -.6 -5.2 0 -3.8C.6 -5.2 1.8 -6 3.4 -6C5.2 -6 7 -4.6 7 -2.2C7 .8 4.4 3.6 0 6.4Z";

pub fn oval(x: f32, y: f32, rx: f32, ry: f32) -> String { format!("M{} {y}a{rx} {ry} 0 1 0 {} 0a{rx} {ry} 0 1 0 {} 0Z", x - rx, rx * 2.0, -rx * 2.0) }

/// 毛色。一只猫只用一组相近的颜色，加一个深色描线
#[derive(Clone, Copy)]
pub struct Fur {
    pub fur: Color,
    pub mark: Color,
    pub line: Color,
    pub blush: Color,
    pub tongue: Color,
    pub heart: Color,
    pub inner: Color,
    pub light: Color,
    /// 头上的花纹
    pub marks: Option<&'static str>,
    /// 右耳和花纹同色
    pub patched: bool,
}

impl Fur {
    pub fn new(coat: Coat) -> Self {
        let (c, marks): ([u32; 8], _) = match coat {
            Coat::Patch => ([0xFDF5EE, 0xB6A59B, 0x5E4B43, 0xF9CDBE, 0xFCC6B5, 0xF0A28E, 0, 0], Some("M9.6 -37C9 -22 24 -10.4 43.4 -11.2C39 -26 26 -36 9.6 -37Z")),
            Coat::Cream => ([0xFBE6D1, 0xE8C19C, 0x6D4B3A, 0xF7BFA6, 0xFBB9A4, 0xF0A08A, 0xF1D3B6, 0], Some("M-9.2 -36.6V-28.4C-9.2 -25 -3.4 -25 -3.4 -28.4V-37.4ZM3.4 -37.4V-28.4C3.4 -25 9.2 -25 9.2 -28.4V-36.6Z")),
            Coat::Apricot => (
                [0xFBCFA4, 0xEFA877, 0x653A27, 0xF7A98C, 0xFBB49F, 0xEE9378, 0xF3B48A, 0xFEE6CF],
                Some("M-2.9 -37.6V-23.4C-2.9 -19.6 2.9 -19.6 2.9 -23.4V-37.6ZM-13.4 -36V-28.8C-13.4 -25.2 -7.8 -25.2 -7.8 -28.8V-37ZM7.8 -37V-28.8C7.8 -25.2 13.4 -25.2 13.4 -28.8V-36ZM-45.2 -1.6H-38.6C-35 -1.6 -35 3.8 -38.6 3.8H-45.2ZM45.2 -1.6H38.6C35 -1.6 35 3.8 38.6 3.8H45.2Z"),
            ),
            Coat::Grey => ([0xB9BFCC, 0x959CAE, 0x3E4352, 0xD9B3B6, 0xF0B3AC, 0xE2A3A0, 0x9AA1B2, 0xD3D7E0], None),
        };
        // 0 是没有这一样
        let [fur, mark, line, blush, tongue, heart, inner, light] = c.map(|v| if v == 0 { Color::CLEAR } else { Color::rgb(v) });
        Self { fur, mark, line, blush, tongue, heart, inner, light, marks, patched: coat == Coat::Patch }
    }
}
