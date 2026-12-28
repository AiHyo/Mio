#![windows_subsystem = "windows"]
#![cfg_attr(not(windows), allow(dead_code))]

mod art;
#[cfg(windows)]
mod gfx;
mod model;
#[cfg(windows)]
mod shell;
mod ui;
mod views;

pub use model::App;

#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() { if !shell::pictures::run() { shell::run(); } }
