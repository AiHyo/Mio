//! 打开面板的快捷键。存成“修饰键-按键”两个数字，编号和 Windows 的一样。
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub mods: u32,
    pub key: u32,
}

pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

impl Combo {
    /// 光按字母会挡住打字，所以至少带上 Ctrl、Alt、Win 里的一个；F1 到 F24 可以单按
    pub fn new(mods: u32, key: u32) -> Option<Self> { (name(key).is_some() && (mods & (ALT | CTRL | WIN) != 0 || (0x70..0x88).contains(&key))).then_some(Self { mods, key }) }
    pub fn read(text: &str) -> Option<Self> {
        let (mods, key) = text.split_once('-')?;
        Self::new(mods.parse().ok()?, key.parse().ok()?)
    }
    pub fn save(self) -> String { format!("{}-{}", self.mods, self.key) }
}

/// 给人看的样子，如 Ctrl + Alt + M
impl fmt::Display for Combo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (bit, word) in [(WIN, "Win"), (CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift")] { if self.mods & bit != 0 { write!(f, "{word} + ")?; } }
        f.write_str(&name(self.key).unwrap_or_default())
    }
}

fn name(key: u32) -> Option<String> {
    let word = match key {
        0x30..=0x39 | 0x41..=0x5A => return char::from_u32(key).map(Into::into),
        0x60..=0x69 => return Some(format!("Num {}", key - 0x60)),
        0x70..=0x87 => return Some(format!("F{}", key - 0x6F)),
        0x20 => "Space",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2D => "Ins",
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        0xDB => "[",
        0xDC => "\\",
        0xDD => "]",
        0xDE => "'",
        _ => return None,
    };
    Some(word.into())
}

#[test]
fn combos() {
    let c = Combo::new(CTRL | ALT, 0x4D).unwrap();
    assert_eq!((c.to_string(), c.save()), ("Ctrl + Alt + M".into(), "3-77".into()));
    assert_eq!(Combo::read("3-77"), Some(c));
    assert!(Combo::new(SHIFT, 0x4D).is_none() && Combo::new(0, 0x41).is_none() && Combo::new(CTRL, 0x11).is_none() && Combo::read("乱写").is_none());
    assert_eq!(Combo::new(0, 0x7B).unwrap().to_string(), "F12");
}
