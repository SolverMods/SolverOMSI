//! The loading screen as a picture, without a window or a graphics card:
//!
//!     cargo run -p omsi-loading --example loading_picture -- <file.png> [width] [height] [seconds]
//!
//! For a look at its artwork (`scripts/make-icons.py`) after a change.

use omsi_loading::{Canvas, GraphicsBackend, LoadingVisualState, Phase, Progress};
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("the picture's file name");
    let mut number = |or: f32| args.next().and_then(|a| a.parse().ok()).unwrap_or(or);
    let (width, height, seconds) = (number(1920.0), number(1080.0), number(2.0));
    let state = LoadingVisualState {
        phase: Phase::Map,
        status: "Loading the map".into(),
        detail: "Tile 42 of 128".into(),
        progress: Progress::count(42, 128),
        backend: Some(GraphicsBackend::Vulkan),
    };
    let mut canvas = Canvas::new();
    let at = Duration::from_secs_f32(seconds);
    canvas.draw(width as u32, height as u32, false, &state, at, Instant::now(), None);
    canvas.save(std::path::Path::new(&file)).expect("the picture is written");
    // (the logo as the game's menu draws it, by the game's own SVG code)
    let logo = include_str!("../../../launcher/ui/logo.svg");
    let pixels = omsi_ui::icons::rasterize_rgba(logo, 64, 64).expect("the logo can be drawn");
    let picture = image::RgbaImage::from_raw(64, 64, pixels).expect("64 x 64 pixels");
    picture.save(file.replace(".png", "-logo.png")).expect("the logo is written");
}
