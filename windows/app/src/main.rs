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
fn main() {
    use shell::{pictures, scan, worker::serve};
    match std::env::args().nth(1).as_deref() {
        Some(pictures::FETCH) => serve(pictures::fetch),
        Some(pictures::DRAW) => serve(pictures::draw),
        Some(scan::READ) => serve(scan::read),
        _ => shell::run(),
    }
}
