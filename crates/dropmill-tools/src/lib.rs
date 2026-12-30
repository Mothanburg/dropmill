#[cfg(test)]
mod examples;
mod execute;
mod image_to_pdf;
mod registry;
mod video;
mod video_compress;
mod video_concat;
mod video_to_webp;

use anyhow::{Result, ensure};
use dropmill_core::*;
use dropmill_i18n::tr;
use dropmill_media::{Info, Media, formats::*};
pub use execute::Report;
use rayon::prelude::*;
pub use registry::*;
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
pub use video::Encoding;

pub use image_to_pdf::IMAGE_TO_PDF;
pub use video_compress::VIDEO_COMPRESS;
pub use video_concat::VIDEO_CONCAT;
pub use video_to_webp::VIDEO_TO_WEBP;

pub const TOOLS: &[Tool] = &[
    VIDEO_COMPRESS,
    VIDEO_TO_WEBP,
    IMAGE_TO_PDF,
    VIDEO_CONCAT,
    #[cfg(test)]
    examples::JOIN,
    #[cfg(test)]
    examples::UPPER,
];

pub const IMAGES_EXT: &[&str] = &["jpg", "jpeg", "jfif", "png", "bmp", "tiff", "tif", "webp"];
pub const VIDEO_EXT: &[&str] = &[
    "mp4", "mov", "m4v", "mkv", "webm", "avi", "ts", "mts", "m2ts", "mpeg", "mpg", "wmv", "flv",
    "3gp", "ogv", "vob", "mxf",
];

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
    pub const ALL: [Self; 3] = [Self::Small, Self::Balanced, Self::High];

    pub fn select<T: Copy>(self, values: [T; 3]) -> T {
        values[self as usize]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Balanced => "balanced",
            Self::High => "high",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Source {
    pub input: Input,
    pub info: Option<Info>,
    pub error: Option<String>,
    pub error_code: Option<ErrorCode>,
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
                    task.phase(Some(i), Phase::Probing);
                    let result = (settings.tool.0.input_spec.probe)(f, &settings.media, task, i);
                    let (info, error) = match result {
                        Ok(m) => (m, None),
                        Err(e) => (None, Some(format!("{e:#}"))),
                    };
                    Ok(Source {
                        input: f.clone(),
                        info,
                        error_code: error.as_ref().map(|_| ErrorCode::ProbeFailed),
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

/// Structured non-parameter batch diagnostics produced during planning.
#[derive(Clone, Debug, Default, Serialize)]
pub struct PlanSummary {
    pub canvas_width: Option<u32>,
    pub canvas_height: Option<u32>,
    pub canvas_fps: Option<f64>,
    pub padded: usize,
    pub silent: usize,
    pub estimated_frames: Option<u64>,
    pub portrait_median: Option<u32>,
    pub landscape_median: Option<u32>,
    pub concat_horizontal: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExecutionPlan {
    pub tool: Tool,
    pub options: std::collections::BTreeMap<&'static str, String>,
    #[serde(skip)]
    recipe: Arc<dyn Recipe>,
    #[serde(skip)]
    pub summary: PlanSummary,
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

impl ExecutionPlan {
    /// Retrying a subset must keep the roots and directory numbering of the full batch.
    pub fn subset(mut self, indices: &[usize]) -> Result<Self> {
        ensure!(
            self.tool.map() && !indices.is_empty() && indices.iter().all(|&i| i < self.items.len()),
            "{}",
            tr("errors.invalid_retry_scope")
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
    let recipe = s.validate()?;
    ensure!(
        !sources.is_empty()
            && inputs
                .files
                .iter()
                .map(|i| &i.path)
                .eq(sources.iter().map(|m| &m.input.path)),
        "{}",
        tr("errors.no_inputs_or_stale_probe")
    );
    let tool = s.tool();
    let bases = s.output.targets(inputs, tool.map(), s.extension())?;
    let outputs = preview(&bases)?;
    let items = sources
        .iter()
        .enumerate()
        .map(|(i, src)| Item {
            source: src.clone(),
            width: 0,
            height: 0,
            fps: None,
            quality: None,
            encoding: None,
            warning: None,
            output: outputs[if tool.map() { i } else { 0 }].clone(),
        })
        .collect();
    let mut p = ExecutionPlan {
        tool,
        recipe: recipe.clone(),
        options: tool
            .0
            .parameter_spec
            .iter()
            .map(|f| (f.key, s.value(f.key).to_owned()))
            .collect(),
        summary: PlanSummary::default(),
        jobs: s.jobs.min(workers()),
        media: s.media.clone(),
        items,
        bases,
        outputs,
        available: vec![],
        encoder: String::new(),
    };
    recipe.plan(&mut p, task)?;
    Ok(p)
}
