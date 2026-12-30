mod execute;
mod pdf;
mod video;
use anyhow::{Context, Result, ensure};
use dropmill_core::*;
use dropmill_media::{Info, Media, image_info};
pub use execute::Report;
use rayon::prelude::*;
use serde::Serialize;
use std::path::PathBuf;
pub use video::Encoding;

const IMAGES_EXT: &[&str] = &["jpg", "jpeg", "jfif", "png", "bmp", "tiff", "tif", "webp"];
const VIDEO_EXT: &[&str] = &[
    "mp4", "mov", "m4v", "mkv", "webm", "avi", "ts", "mts", "m2ts", "mpeg", "mpg", "wmv", "flv",
    "3gp", "ogv", "vob", "mxf",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Vzip,
    V2webp,
    Im2pdf,
    Vcat,
}
pub const TOOLS: [Tool; 4] = [Tool::Vzip, Tool::V2webp, Tool::Im2pdf, Tool::Vcat];
impl Tool {
    pub fn descriptor(self) -> ToolDescriptor {
        use ExecutionModel::*;
        use Tool::*;
        let (id, title, icon, description, model, capabilities): (_, _, _, _, _, &[&str]) =
            match self {
                Vzip => (
                    "vzip",
                    "视频压缩",
                    "↘",
                    "批量调整编码与尺寸",
                    Map,
                    &["sort", "suffix", "format", "quality"],
                ),
                V2webp => (
                    "v2webp",
                    "视频转动图",
                    "▷",
                    "将视频转换为 WebP",
                    Map,
                    &["sort", "suffix", "quality", "loop"],
                ),
                Im2pdf => (
                    "im2pdf",
                    "图片合成 PDF",
                    "▤",
                    "按顺序生成多页文档",
                    Reduce,
                    &["sort", "quality"],
                ),
                Vcat => (
                    "vcat",
                    "视频合并",
                    "⊞",
                    "合成为连续视频",
                    Reduce,
                    &["sort", "format", "quality", "canvas"],
                ),
            };
        let (category, extensions) = if self == Im2pdf {
            (Category::Image, IMAGES_EXT)
        } else {
            (Category::Video, VIDEO_EXT)
        };
        ToolDescriptor {
            id,
            title,
            icon,
            description,
            model,
            category,
            extensions,
            capabilities,
        }
    }
    pub fn map(self) -> bool {
        self.descriptor().model == ExecutionModel::Map
    }
}
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
pub enum Size {
    #[default]
    Auto,
    Original,
    Pixels(u32),
}
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
pub enum Rate {
    #[default]
    Auto,
    Original,
    Fps(f64),
}
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
pub enum Quality {
    Small,
    #[default]
    Balanced,
    High,
}
impl Quality {
    pub fn select<T: Copy>(self, values: [T; 3]) -> T {
        values[self as usize]
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct VideoOptions {
    pub format: String,
    pub codec: String,
    pub encoder: String,
    pub audio: bool,
    pub crf: Option<u8>,
    pub preset: String,
}
#[derive(Clone, Debug, Serialize)]
pub enum ToolOptions {
    Pdf {
        jpeg: Option<u8>,
    },
    Webp {
        quality: Option<u8>,
        loops: u16,
        preset: String,
    },
    Compress(VideoOptions),
    Merge {
        video: VideoOptions,
        portrait: Option<bool>,
    },
}
#[derive(Clone, Debug)]
pub struct Settings {
    pub options: ToolOptions,
    pub size: Size,
    pub rate: Rate,
    pub quality: Quality,
    pub output: Destination,
    pub jobs: usize,
    pub media: Media,
}
impl Settings {
    pub fn new(tool: Tool) -> Self {
        let video = VideoOptions {
            format: "mp4".into(),
            codec: if tool == Tool::Vzip { "h265" } else { "h264" }.into(),
            encoder: "auto".into(),
            audio: true,
            crf: None,
            preset: "medium".into(),
        };
        let options = match tool {
            Tool::Im2pdf => ToolOptions::Pdf { jpeg: None },
            Tool::V2webp => ToolOptions::Webp {
                quality: None,
                loops: 0,
                preset: "drawing".into(),
            },
            Tool::Vzip => ToolOptions::Compress(video),
            Tool::Vcat => ToolOptions::Merge {
                video,
                portrait: None,
            },
        };
        Self {
            options,
            size: Size::Auto,
            rate: Rate::Auto,
            quality: Quality::Balanced,
            output: Destination::default(),
            jobs: workers(),
            media: Media::default(),
        }
    }
    pub fn tool(&self) -> Tool {
        match self.options {
            ToolOptions::Pdf { .. } => Tool::Im2pdf,
            ToolOptions::Webp { .. } => Tool::V2webp,
            ToolOptions::Compress(_) => Tool::Vzip,
            ToolOptions::Merge { .. } => Tool::Vcat,
        }
    }
    pub fn video(&self) -> Option<&VideoOptions> {
        match &self.options {
            ToolOptions::Compress(v) | ToolOptions::Merge { video: v, .. } => Some(v),
            _ => None,
        }
    }
    pub fn extension(&self) -> &str {
        self.video().map_or(
            if self.tool() == Tool::Im2pdf {
                "pdf"
            } else {
                "webp"
            },
            |v| v.format.as_str(),
        )
    }
    pub fn image_quality(&self) -> Option<u8> {
        match self.options {
            ToolOptions::Pdf { jpeg } => Some(jpeg.unwrap_or(self.quality.select([60, 75, 88]))),
            ToolOptions::Webp { quality, .. } => {
                Some(quality.unwrap_or(self.quality.select([45, 60, 80])))
            }
            _ => None,
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(self.jobs > 0, "jobs 必须大于零");
        if let Size::Pixels(n) = self.size {
            ensure!((2..=32768).contains(&n), "尺寸范围 2–32768")
        }
        if let Rate::Fps(f) = self.rate {
            ensure!(f > 0. && f <= 240., "帧率范围 (0, 240]")
        }
        if let Some(v) = self.video() {
            ensure!(
                matches!(v.format.as_str(), "mp4" | "mkv")
                    && matches!(v.codec.as_str(), "h264" | "h265"),
                "仅支持 MP4/MKV 与 H.264/H.265"
            );
            ensure!(
                matches!(
                    v.preset.as_str(),
                    "ultrafast"
                        | "superfast"
                        | "veryfast"
                        | "faster"
                        | "fast"
                        | "medium"
                        | "slow"
                        | "slower"
                        | "veryslow"
                ),
                "无效预设"
            );
            ensure!(v.crf.is_none_or(|v| v <= 51), "CRF 范围 0–51");
        }
        if let ToolOptions::Webp { preset, .. } = &self.options {
            ensure!(
                matches!(
                    preset.as_str(),
                    "default" | "picture" | "photo" | "drawing" | "icon" | "text"
                ),
                "无效 WebP 预设"
            )
        }
        if let ToolOptions::Pdf { jpeg: Some(q) }
        | ToolOptions::Webp {
            quality: Some(q), ..
        } = self.options
        {
            ensure!((1..=100).contains(&q), "质量范围 1–100")
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Source {
    pub input: Input,
    pub info: Option<Info>,
    pub error: Option<String>,
}
pub fn probe(files: &[Input], settings: &Settings, task: &Task) -> Result<Vec<Source>> {
    probe_from(files, settings, task, 0)
}
pub fn probe_from(
    files: &[Input],
    settings: &Settings,
    task: &Task,
    offset: usize,
) -> Result<Vec<Source>> {
    let mut sources = Vec::with_capacity(files.len());
    // Yield between small batches so a large import cannot monopolize the pool.
    let jobs = settings.jobs.clamp(1, workers());
    for (batch, group) in files.chunks(jobs).enumerate() {
        let part = CPU.install(|| {
            group
                .par_iter()
                .enumerate()
                .map(|(i, f)| {
                    let i = i + offset + batch * jobs;
                    task.cancel.check()?;
                    task.phase(Some(i), "探测中");
                    let result = if settings.tool() == Tool::Im2pdf {
                        image_info(&f.path)
                    } else {
                        settings.media.probe(&f.path, task, Some(i))
                    };
                    let (info, error) = match result {
                        Ok(m) => (Some(m), None),
                        Err(e) => (None, Some(format!("{e:#}"))),
                    };
                    Ok(Source {
                        input: f.clone(),
                        info,
                        error,
                    })
                })
                .collect::<Result<Vec<_>>>()
        })?;
        sources.extend(part);
    }
    task.cancel.check()?;
    Ok(sources)
}

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub source: Source,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f64>,
    pub quality: Option<u8>,
    pub encoding: Option<Encoding>,
    pub warning: Option<String>,
    pub output: PathBuf,
}
#[derive(Clone, Debug, Serialize)]
pub struct ExecutionPlan {
    pub tool: Tool,
    pub options: ToolOptions,
    pub quality: Quality,
    pub rate: Rate,
    pub jobs: usize,
    pub media: Media,
    pub available: Vec<String>,
    pub encoder: String,
    pub items: Vec<Item>,
    pub outputs: Vec<PathBuf>,
    #[serde(skip)]
    bases: Vec<PathBuf>,
}
fn median(mut values: Vec<u32>) -> Option<u32> {
    values.sort_unstable();
    let n = values.len();
    if n == 0 {
        return None;
    }
    Some(values[n / 2].midpoint(values[(n - 1) / 2]))
}
fn even(x: u32) -> u32 {
    (x / 2 * 2).max(2)
}
fn fit(m: &Info, side: u32, long: bool) -> (u32, u32) {
    let edge = if long {
        m.width.max(m.height)
    } else {
        m.short()
    };
    let scale = (side as f64 / edge as f64).min(1.);
    let dim = |n: u32| {
        let x = (n as f64 * scale).round() as u32;
        if long { x.max(1) } else { even(x) }
    };
    (dim(m.width), dim(m.height))
}
struct Recommendation {
    portrait: u32,
    landscape: u32,
    canvas: (u32, u32),
    fps: f64,
}
fn recommend(sources: &[Source], settings: &Settings) -> Recommendation {
    let info: Vec<_> = sources.iter().filter_map(|s| s.info.as_ref()).collect();
    let width = |h: bool, cap| {
        median(
            info.iter()
                .filter(|v| v.horizontal() == h)
                .map(|v| v.width)
                .collect(),
        )
        .unwrap_or(cap)
        .min(cap)
    };
    let use_time = info.iter().all(|m| m.seconds.is_some());
    let weight = |h: bool| {
        info.iter()
            .filter(|m| m.horizontal() == h)
            .map(|m| if use_time { m.seconds.unwrap() } else { 1. })
            .sum::<f64>()
    };
    let horizontal = match settings.options {
        ToolOptions::Merge {
            portrait: Some(p), ..
        } => !p,
        _ => weight(true) >= weight(false),
    };
    let side = median(
        info.iter()
            .filter(|v| v.horizontal() == horizontal)
            .map(|m| m.short())
            .collect(),
    )
    .or_else(|| median(info.iter().map(|v| v.short()).collect()))
    .unwrap_or(720);
    let short = even(match settings.size {
        Size::Auto => side.min(1080),
        Size::Original => side,
        Size::Pixels(n) => n,
    });
    let long = even((short as f64 * 16. / 9.).round() as u32 + 1);
    let fps = match settings.rate {
        Rate::Fps(f) => f,
        _ => info
            .iter()
            .filter_map(|m| m.fps)
            .reduce(f64::max)
            .unwrap_or(30.)
            .min(60.),
    };
    Recommendation {
        portrait: width(false, 1440),
        landscape: width(true, 2160),
        canvas: if horizontal {
            (long, short)
        } else {
            (short, long)
        },
        fps,
    }
}
impl ExecutionPlan {
    /// Retrying a subset must keep the roots and directory numbering of the full batch.
    pub fn subset(mut self, indices: &[usize]) -> Result<Self> {
        ensure!(
            self.tool.map() && !indices.is_empty() && indices.iter().all(|&i| i < self.items.len()),
            "无效重试范围"
        );
        self.items = indices.iter().map(|&i| self.items[i].clone()).collect();
        self.outputs = indices.iter().map(|&i| self.outputs[i].clone()).collect();
        self.bases = indices.iter().map(|&i| self.bases[i].clone()).collect();
        Ok(self)
    }
}
pub fn plan(
    inputs: &Inputs,
    sources: &[Source],
    s: &Settings,
    task: &Task,
) -> Result<ExecutionPlan> {
    s.validate()?;
    ensure!(
        !sources.is_empty()
            && inputs
                .files
                .iter()
                .map(|i| &i.path)
                .eq(sources.iter().map(|m| &m.input.path)),
        "没有输入或探测结果已过期"
    );
    let tool = s.tool();
    let rec = recommend(sources, s);
    let bases = s.output.targets(inputs, tool.map(), s.extension())?;
    let outputs = preview(&bases)?;
    let mut available = vec![];
    let mut encoder = String::new();
    if tool != Tool::Im2pdf {
        task.phase(None, "检测编码器");
        let codec = s.video().map_or("webp", |v| v.codec.as_str());
        available = s.media.encoders(codec, task)?;
        let requested = s.video().map_or("auto", |v| v.encoder.as_str());
        encoder = available
            .iter()
            .find(|v| {
                if requested != "auto" {
                    *v == requested
                } else {
                    s.video()
                        .is_none_or(|o| o.crf.is_none() || v.starts_with("lib"))
                }
            })
            .with_context(|| format!("编码器不可用 {requested}"))?
            .clone();
        ensure!(
            encoder.starts_with("lib") || s.video().unwrap().crf.is_none(),
            "CRF 仅适用于软件编码"
        );
    }
    let items = sources
        .iter()
        .enumerate()
        .map(|(i, source)| {
            let empty = Info::default();
            let m = source.info.as_ref().unwrap_or(&empty);
            let mut warning = m.hdr.then(|| "HDR 素材未做色调映射".to_owned());
            let mut fps = match s.rate {
                Rate::Fps(v) => Some(v),
                _ => m.fps,
            };
            let quality = s.image_quality();
            let (width, height) = match &s.options {
                ToolOptions::Pdf { .. } => {
                    let w = match s.size {
                        Size::Auto => {
                            if m.horizontal() {
                                rec.landscape
                            } else {
                                rec.portrait
                            }
                        }
                        Size::Original => m.width,
                        Size::Pixels(n) => n,
                    };
                    (
                        w,
                        (m.height as f64 * w as f64 / m.width.max(1) as f64)
                            .round()
                            .max(1.) as u32,
                    )
                }
                ToolOptions::Webp { .. } => {
                    if s.rate == Rate::Auto {
                        fps = Some(m.fps.unwrap_or(15.).min(15.))
                    }
                    let dims = fit(
                        m,
                        match s.size {
                            Size::Pixels(n) => n,
                            Size::Original => u32::MAX,
                            _ => 1000,
                        },
                        true,
                    );
                    if m.seconds.unwrap_or(0.) > 30. || dims.0.max(dims.1) > 1600 {
                        warning = Some("动图可能较大".into())
                    }
                    dims
                }
                ToolOptions::Compress(_) => fit(
                    m,
                    match s.size {
                        Size::Pixels(n) => n,
                        Size::Original => u32::MAX,
                        _ => 720,
                    },
                    false,
                ),
                ToolOptions::Merge { .. } => {
                    fps = Some(rec.fps);
                    rec.canvas
                }
            };
            let encoding = s
                .video()
                .map(|v| Encoding::recommend(v, &encoder, width.min(height), fps, s.quality));
            Item {
                encoding,
                source: source.clone(),
                width,
                height,
                fps,
                quality,
                warning,
                output: outputs[if tool.map() { i } else { 0 }].clone(),
            }
        })
        .collect();
    Ok(ExecutionPlan {
        tool,
        options: s.options.clone(),
        quality: s.quality,
        rate: s.rate,
        jobs: s.jobs.min(workers()),
        media: s.media.clone(),
        available,
        encoder,
        items,
        outputs,
        bases,
    })
}
