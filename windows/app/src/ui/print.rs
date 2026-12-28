//! 一张取好的图。画过一次，像素就交给显示用的那一层，不在这里再留一份。
use std::cell::RefCell;

pub struct Print {
    pub across: u32,
    pub down: u32,
    /// 每个像素四字节，蓝绿红透，颜色已经乘过透明度
    pub pixels: RefCell<Vec<u8>>,
    #[cfg(windows)]
    pub face: RefCell<Option<windows::UI::Composition::CompositionDrawingSurface>>,
}
impl Print {
    pub fn new(across: u32, down: u32, pixels: Vec<u8>) -> Self {
        Self {
            across,
            down,
            pixels: RefCell::new(pixels),
            #[cfg(windows)]
            face: RefCell::default(),
        }
    }
    pub fn weight(&self) -> usize { self.across as usize * self.down as usize * 4 }
}
