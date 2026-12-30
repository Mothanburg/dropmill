mod navigation;
mod params;
#[cfg(target_os = "linux")]
mod screenshots;
mod workspace;

use crate::state::Tab;
use std::{sync::Mutex, time::Duration};

/// Serializes tests that mutate the process-global `rust-i18n` locale.
pub static LOCALE_LOCK: Mutex<()> = Mutex::new(());

pub fn settle(tab: &mut Tab) {
    let start = std::time::Instant::now();
    while tab.busy() {
        tab.poll();
        assert!(start.elapsed().as_secs() < 30, "worker timed out");
        std::thread::sleep(Duration::from_millis(3));
    }
}

pub fn fixture(count: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("0.png");
    image::RgbImage::new(32, 48).save(&first).unwrap();
    for i in 1..count {
        std::fs::copy(&first, dir.path().join(format!("{i}.png"))).unwrap();
    }
    dir
}

pub fn mixed_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    image::RgbImage::new(600, 900)
        .save(dir.path().join("portrait.png"))
        .unwrap();
    image::RgbImage::new(1600, 900)
        .save(dir.path().join("landscape.png"))
        .unwrap();
    dir
}
