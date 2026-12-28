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
    use shell::{pictures, scan, setup, update, worker::serve};
    match std::env::args().nth(1).as_deref() {
        Some(pictures::FETCH) => serve(pictures::fetch, 120),
        Some(pictures::DRAW) => serve(pictures::draw, 120),
        Some(scan::READ) => serve(scan::read, 120),
        Some(update::UPDATE) => serve(update::run, 1800),
        Some(setup::REMOVE) => setup::remove(),
        _ => shell::run(),
    }
}
