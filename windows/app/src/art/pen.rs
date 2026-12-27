use std::rc::Rc;

use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Matrix3x2;

use super::cat::{Pen, Xf};
use super::shape::Shape;
use crate::gfx::{Gfx, brush};
use crate::ui::node::Color;

/// 用系统的画笔画猫。没变过的形状沿用上一帧准备好的
#[derive(Default)]
pub struct Kept(Vec<Option<(Shape, ID2D1PathGeometry)>>);

pub struct Brush<'a> {
    pub gfx: &'a Gfx,
    pub ctx: &'a ID2D1DeviceContext,
    pub kept: &'a mut Kept,
    /// 画布本身放在哪、放多大
    pub base: Matrix3x2,
}

impl Pen for Brush<'_> {
    fn draw(&mut self, id: usize, shape: &Shape, at: Xf, fill: Color, ink: Color, width: f32, (from, to): (f32, f32)) {
        let kept = &mut self.kept.0;
        if kept.len() <= id { kept.resize_with(id + 1, || None); }
        let slot = &mut kept[id];
        if !slot.as_ref().is_some_and(|(s, _)| Rc::ptr_eq(s, shape)) { *slot = self.gfx.shape(shape).ok().map(|g| (shape.clone(), g)); }
        let Some((_, g)) = slot else { return };
        let m = Matrix3x2 { m11: at.a, m12: at.b, m21: at.c, m22: at.d, m31: at.x, m32: at.y };
        unsafe {
            self.ctx.SetTransform(&(m * self.base));
            if fill.a() > 0.0 && let Ok(b) = brush(self.ctx, fill) { self.ctx.FillGeometry(&*g, &b, None); }
            if ink.a() == 0.0 { return; }
            let Ok(b) = brush(self.ctx, ink) else { return };
            // 只描其中一段：当成虚线，头一段空着，中间一段实的
            let part = if from > 0.0 || to < 1.0 { g.ComputeLength(None, 0.1).ok().and_then(|long| self.gfx.dashed(from * long / width, (to - from) * long / width).ok()) } else { None };
            self.ctx.DrawGeometry(&*g, &b, width, part.as_ref().unwrap_or(&self.gfx.round));
        }
    }
}
