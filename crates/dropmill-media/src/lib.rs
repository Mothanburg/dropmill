pub mod formats;
mod process;

use anyhow::{Context, Result, ensure};
use dropmill_core::{PROBES, Task};
use dropmill_i18n::tr;
use image::{
    DynamicImage, ImageDecoder, ImageReader, codecs::jpeg::JpegEncoder, imageops::FilterType,
};
pub use process::*;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Default)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    pub orientation: i32,
    pub codec: String,
    pub fps: Option<f64>,
    pub seconds: Option<f64>,
    pub audio: bool,
    pub audio_codec: Option<String>,
    pub hdr: bool,
}

impl Info {
    pub fn horizontal(&self) -> bool {
        self.width >= self.height
    }

    pub fn short(&self) -> u32 {
        self.width.min(self.height)
    }
}

pub fn image_info(path: &Path) -> Result<Info> {
    let mut d = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let (mut width, mut height) = d.dimensions();
    let orientation = d.orientation()?.to_exif() as i32;
    if orientation >= 5 {
        std::mem::swap(&mut width, &mut height);
    }
    ensure!(
        width > 0 && height > 0,
        "{}",
        tr("errors.invalid_dimensions")
    );
    Ok(Info {
        width,
        height,
        orientation,
        ..Info::default()
    })
}

pub fn jpeg(path: &Path, width: u32, quality: u8) -> Result<(Vec<u8>, u32, u32)> {
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    if width < img.width() {
        img = img.resize(width, u32::MAX, FilterType::Lanczos3);
    }
    let rgb = if img.color().has_alpha() {
        let rgba = img.into_rgba8();
        image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            let [r, g, b, a] = rgba.get_pixel(x, y).0;
            image::Rgb([r, g, b].map(|v| 255 - (((255 - v) as u16 * a as u16 + 127) / 255) as u8))
        })
    } else {
        img.into_rgb8()
    };
    let mut data = vec![];
    JpegEncoder::new_with_quality(&mut data, quality).encode_image(&rgb)?;
    Ok((data, rgb.width(), rgb.height()))
}

fn number(v: &Value) -> Option<f64> {
    let value = v.as_f64().or_else(|| v.as_str()?.parse().ok())?;
    (value.is_finite() && value > 0.).then_some(value)
}

fn rate(v: &Value) -> Option<f64> {
    let s = v.as_str()?;
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    let fps = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
    (fps.is_finite() && fps > 0.).then_some(fps)
}

pub fn parse_probe(data: &[u8]) -> Result<Info> {
    let json: Value = serde_json::from_slice(data)?;
    let streams = json["streams"]
        .as_array()
        .with_context(|| tr("errors.no_media_streams"))?;
    let v = streams
        .iter()
        .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1)
        .with_context(|| tr("errors.no_video_stream"))?;
    let mut width = number(&v["width"]).with_context(|| tr("errors.invalid_video_width"))? as u32;
    let mut height =
        number(&v["height"]).with_context(|| tr("errors.invalid_video_height"))? as u32;
    if let Some(sar) = v["sample_aspect_ratio"]
        .as_str()
        .and_then(|s| rate(&Value::String(s.replace(':', "/"))))
    {
        width = (f64::from(width) * sar).round().max(1.) as u32;
    }
    let orientation = v["side_data_list"]
        .as_array()
        .and_then(|l| l.iter().find_map(|i| i["rotation"].as_i64()))
        .or_else(|| v["tags"]["rotate"].as_str()?.parse().ok())
        .unwrap_or(0) as i32;
    if orientation.rem_euclid(180) == 90 {
        std::mem::swap(&mut width, &mut height);
    }
    Ok(Info {
        width,
        height,
        orientation,
        codec: v["codec_name"].as_str().unwrap_or("?").into(),
        fps: rate(&v["avg_frame_rate"]).or_else(|| rate(&v["r_frame_rate"])),
        seconds: number(&v["duration"]).or_else(|| number(&json["format"]["duration"])),
        audio_codec: streams
            .iter()
            .find(|s| s["codec_type"] == "audio")
            .and_then(|s| s["codec_name"].as_str())
            .map(str::to_owned),
        audio: streams.iter().any(|s| s["codec_type"] == "audio"),
        hdr: matches!(
            v["color_transfer"].as_str(),
            Some("smpte2084" | "arib-std-b67")
        ),
    })
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Media {
    pub directory: Option<PathBuf>,
}

impl Media {
    pub fn probe(&self, path: &Path, task: &Task, index: Option<usize>) -> Result<Info> {
        let _slot = PROBES.acquire(task, index)?;
        self.probe_in_slot(path, task)
    }

    // Encoder trials already hold a probe permit. Reacquiring it here could
    // deadlock when every slot is running a trial.
    fn probe_in_slot(&self, path: &Path, task: &Task) -> Result<Info> {
        let mut cmd = self.command("ffprobe");
        cmd.args([
            "-v",
            "error",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
            "-i",
        ])
        .arg(path);
        parse_probe(&run(cmd, task, None, Some(40))?)
    }
}
