use super::*;
use anyhow::Context;
use dropmill_i18n::{t, tr};
use std::collections::BTreeMap;
use tempfile::NamedTempFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Number,
    Name,
    Resolution,
    Bytes,
    Duration,
    OutputSize,
    Fps,
    Status,
    Source,
    Target,
    Codec,
    Frames,
    Page,
}

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Choice(&'static [&'static str]),
    Size,
    Fps(bool),
    Number(u32, u32),
    Encoder,
    Format,
    Audio,
    Codec,
    Quality,
}

#[derive(Debug, Clone, Copy)]
pub struct Parameter {
    pub key: &'static str,
    pub label_key: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub advanced: bool,
}

impl Parameter {
    pub const fn new(
        key: &'static str,
        label_key: &'static str,
        kind: Kind,
        default: &'static str,
    ) -> Self {
        Self {
            key,
            label_key,
            kind,
            default,
            advanced: false,
        }
    }

    pub const fn advanced(mut self) -> Self {
        self.advanced = true;
        self
    }

    pub fn label(self) -> String {
        tr(self.label_key)
    }

    pub fn choices(self, s: &Settings) -> Vec<&'static str> {
        let fmt = container(s.value("format"));
        match self.kind {
            Kind::Audio => fmt.map_or(vec![], |c| vec![c.audio, "none"]),
            Kind::Codec => fmt.map_or(vec![], |c| c.codecs.iter().map(|v| v.id).collect()),
            _ => self.all_choices(),
        }
    }

    /// The CLI accepts the union, then validates the combination once all
    /// arguments (including a possible output extension) have been parsed.
    pub fn all_choices(self) -> Vec<&'static str> {
        let mut values = match self.kind {
            Kind::Audio => FORMATS.iter().map(|c| c.audio).chain(["none"]).collect(),
            Kind::Codec => FORMATS
                .iter()
                .flat_map(|c| c.codecs.iter().map(|v| v.id))
                .collect(),
            Kind::Choice(v) => v.to_vec(),
            Kind::Quality => vec!["small", "balanced", "high"],
            Kind::Format => FORMATS.iter().map(|c| c.ext).collect(),
            _ => vec![],
        };
        let mut seen = std::collections::HashSet::new();
        values.retain(|v| seen.insert(*v));
        values
    }

    pub fn visible(self, s: &Settings) -> bool {
        self.visible_with_plan(s, None)
    }

    pub fn visible_with_plan(self, s: &Settings, plan: Option<&ExecutionPlan>) -> bool {
        let mpeg = s.value("codec") == "mpeg4";
        match self.key {
            "qscale" => mpeg,
            "crf" | "preset" if s.field("encoder").is_some() => {
                if mpeg {
                    return false;
                }
                let encoder = s.value("encoder");
                if encoder != "auto" {
                    backend(encoder) == Backend::Software
                } else if let Some(resolved) = plan.filter(|p| !p.encoder.is_empty()) {
                    backend(&resolved.encoder) == Backend::Software
                } else {
                    true
                }
            }
            _ => true,
        }
    }

    fn validate(self, s: &Settings) -> Result<()> {
        let v = s.value(self.key);
        match self.kind {
            Kind::Number(min, max) => ensure!(
                (v == "auto" && self.default == "auto")
                    || v.parse::<u32>().is_ok_and(|n| (min..=max).contains(&n)),
                "{min} – {max}"
            ),
            Kind::Size => ensure!(
                matches!(v, "auto" | "original")
                    || v.parse::<u32>().is_ok_and(|n| (2..=32768).contains(&n)),
                "auto / original / 2 – 32768"
            ),
            Kind::Fps(original) => ensure!(
                v == "auto"
                    || (original && v == "original")
                    || v.parse::<f64>().is_ok_and(|f| f > 0. && f <= 240.),
                "0 < fps ≤ 240"
            ),
            Kind::Encoder => ensure!(!v.is_empty(), "{}", tr("errors.empty_encoder")),
            _ => ensure!(
                self.choices(s).contains(&v),
                "{} ∉ {}",
                v,
                self.choices(s).join(", ")
            ),
        }
        Ok(())
    }
}

pub(crate) const QUALITY: Parameter =
    Parameter::new("quality", "params.quality", Kind::Quality, "balanced");

#[derive(Debug, Clone, Copy)]
pub struct InputSpec {
    pub extensions: &'static [&'static str],
    pub probe: fn(&Input, &Media, &Task, usize) -> Result<Option<Info>>,
    pub ffmpeg: bool,
    pub preview: bool,
}

pub(crate) const VIDEO_INPUT: InputSpec = InputSpec {
    extensions: VIDEO_EXT,
    probe: |f, m, t, i| m.probe(&f.path, t, Some(i)).map(Some),
    ffmpeg: true,
    preview: false,
};

#[derive(Debug)]
pub struct Definition {
    pub id: &'static str,
    pub title_key: &'static str,
    pub icon: &'static str,
    pub description_key: &'static str,
    pub action_key: &'static str,
    pub model: ExecutionModel,
    pub category: Category,
    pub extension: &'static str,
    pub input_spec: InputSpec,
    pub parameter_spec: &'static [Parameter],
    pub table_spec: &'static [Column],
    pub optional: &'static [Column],
    pub compile: fn(&Settings) -> Result<Arc<dyn Recipe>>,
    pub result_summary: fn(u64, u64) -> String,
}

impl Definition {
    pub fn title(&self) -> String {
        tr(self.title_key)
    }

    pub fn description(&self) -> String {
        tr(self.description_key)
    }

    pub fn action(&self) -> String {
        tr(self.action_key)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tool(pub &'static Definition);

impl PartialEq for Tool {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

impl Eq for Tool {}

impl Serialize for Tool {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0.id)
    }
}

impl Tool {
    pub fn descriptor(self) -> &'static Definition {
        self.0
    }

    pub fn map(self) -> bool {
        self.0.model == ExecutionModel::Map
    }
}

/// Effective value shown inside an un-overridden inspector control.
#[derive(Clone, Debug, PartialEq)]
pub enum EffectiveDisplay {
    Blank,
    AutoPending,
    Original,
    Value { text: String, numeric: Option<f64> },
    AutoLabeled { text: String, numeric: Option<f64> },
}

impl EffectiveDisplay {
    pub fn numeric(&self) -> Option<f64> {
        match self {
            Self::Value { numeric, .. } | Self::AutoLabeled { numeric, .. } => *numeric,
            Self::Blank | Self::AutoPending | Self::Original => None,
        }
    }

    pub fn placeholder(&self) -> String {
        match self {
            Self::Blank => String::new(),
            Self::AutoPending => tr("options.auto"),
            Self::Original => tr("options.original"),
            Self::Value { text, .. } | Self::AutoLabeled { text, .. } => text.clone(),
        }
    }
}

/// The only type erasure boundary. A recipe owns validated, tool-specific options.
pub trait Recipe: Send + Sync + std::fmt::Debug {
    fn plan(&self, plan: &mut ExecutionPlan, task: &Task) -> Result<()>;
    fn execute(
        &self,
        plan: &ExecutionPlan,
        i: usize,
        task: &Task,
        work: &Path,
        out: &mut NamedTempFile,
    ) -> Result<()>;
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub tool: Tool,
    pub values: BTreeMap<&'static str, String>,
    pub output: Destination,
    pub jobs: usize,
    pub media: Media,
}

fn format_fps(fps: f64) -> String {
    if (fps - fps.round()).abs() < 0.01 {
        format!("{}", fps.round() as u32)
    } else {
        format!("{fps:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

impl Settings {
    pub fn new(tool: Tool) -> Self {
        Self {
            tool,
            values: BTreeMap::new(),
            output: Destination::default(),
            jobs: workers(),
            media: Media::default(),
        }
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn field(&self, key: &str) -> Option<Parameter> {
        self.tool
            .0
            .parameter_spec
            .iter()
            .find(|f| f.key == key)
            .copied()
    }

    pub fn value(&self, key: &str) -> &str {
        if let Some(v) = self.values.get(key) {
            return v;
        }
        let Some(f) = self.field(key) else { return "" };
        if matches!(f.kind, Kind::Codec | Kind::Audio) {
            let choices = f.choices(self);
            if !choices.contains(&f.default) {
                return choices.first().copied().unwrap_or("");
            }
        }
        f.default
    }

    pub fn is_overridden(&self, key: &str) -> bool {
        self.values
            .get(key)
            .is_some_and(|v| self.field(key).is_some_and(|f| v != f.default))
    }

    pub fn advanced_override_count(&self, plan: Option<&ExecutionPlan>) -> usize {
        self.tool
            .0
            .parameter_spec
            .iter()
            .filter(|f| f.advanced && f.visible_with_plan(self, plan) && self.is_overridden(f.key))
            .count()
    }

    pub fn extension(&self) -> &str {
        if self.field("format").is_some() {
            self.value("format")
        } else {
            self.tool.0.extension
        }
    }

    pub fn reset_field(&mut self, key: &str) -> bool {
        self.values.remove(key).is_some()
    }

    /// Interactive updates preserve compatible choices. Explicit CLI conflicts are validated unchanged.
    pub fn change(&mut self, key: &str, v: &str) -> Result<bool> {
        let mut next = self.clone();
        let f = self
            .field(key)
            .with_context(|| tr("errors.unknown_parameter"))?;
        if v == f.default {
            next.values.remove(f.key);
        } else {
            next.values.insert(f.key, v.into());
        }
        f.validate(&next)?;
        let mut adjusted = false;
        if key == "quality" {
            for k in ["jpeg-quality", "webp-quality", "crf", "qscale", "bitrate"] {
                next.values.remove(k);
            }
        }
        if matches!(f.kind, Kind::Format | Kind::Codec) {
            for k in ["codec", "audio"] {
                if next
                    .field(k)
                    .is_some_and(|f| !f.choices(&next).contains(&self.value(k)))
                {
                    next.values.remove(k);
                    adjusted = true;
                }
            }
            if self.value("codec") != next.value("codec") {
                for k in ["encoder", "crf", "qscale", "bitrate", "preset"] {
                    adjusted |= next.values.remove(k).is_some();
                }
            }
        }
        if key == "encoder" && backend(v) != Backend::Software {
            for k in ["crf", "preset"] {
                adjusted |= next.values.remove(k).is_some();
            }
        }
        if matches!(key, "bitrate" | "crf" | "qscale") && v != "auto" {
            for k in ["bitrate", "crf", "qscale"] {
                if k != key {
                    adjusted |= next.values.remove(k).is_some();
                }
            }
        }
        next.validate()?;
        *self = next;
        Ok(adjusted)
    }

    pub fn set_path(&mut self, path: &Path, interactive: bool) -> Result<bool> {
        ensure!(
            !self.tool.map() && !path.is_dir(),
            "{}",
            tr("errors.expected_file_path")
        );
        let name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .filter(|n| valid_name(n))
            .with_context(|| tr("errors.invalid_file_name"))?;
        let mut adjusted = false;
        if let Some(ext) = path.extension() {
            let ext = ext.to_string_lossy().to_ascii_lowercase();
            if ext != self.extension() {
                ensure!(
                    self.field("format").is_some()
                        && (interactive || !self.values.contains_key("format")),
                    "{}",
                    t!("errors.unexpected_extension", ext = ext.as_str())
                );
                if interactive {
                    adjusted = self.change("format", &ext)?;
                } else {
                    ensure!(
                        container(&ext).is_some(),
                        "{}",
                        t!("errors.unsupported_extension", ext = ext.as_str())
                    );
                    self.values.insert("format", ext);
                }
            }
        }
        self.output.name = Some(name.into());
        self.output.dir = Some(
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .into(),
        );
        Ok(adjusted)
    }

    pub fn validate(&self) -> Result<Arc<dyn Recipe>> {
        ensure!(self.jobs > 0, "jobs > 0");
        for f in self.tool.0.parameter_spec {
            f.validate(self).with_context(|| format!("--{}", f.key))?;
        }
        (self.tool.0.compile)(self)
    }

    pub fn effective_quality_preset(&self, plan: Option<&ExecutionPlan>) -> Option<Quality> {
        if self.is_overridden("bitrate") {
            return None;
        }
        if let Some(v) = self.number::<u8>("jpeg-quality") {
            return Quality::ALL
                .into_iter()
                .find(|q| q.select(image_to_pdf::JPEG_QUALITIES) == v);
        }
        if let Some(v) = self.number::<u8>("webp-quality") {
            return Quality::ALL
                .into_iter()
                .find(|q| q.select(video_to_webp::WEBP_QUALITIES) == v);
        }
        if let Some(v) = self.number::<u8>("qscale") {
            return Quality::ALL
                .into_iter()
                .find(|q| q.select(video::QSCALE_VALUES) == v);
        }
        if let Some(v) = self.number::<u8>("crf") {
            let edge = self.reference_edge(plan);
            let codec = self.value("codec");
            return Quality::ALL
                .into_iter()
                .find(|q| Encoding::baseline_crf(codec, edge, *q) == v);
        }
        Some(self.quality())
    }

    fn reference_edge(&self, plan: Option<&ExecutionPlan>) -> u32 {
        if let Some(p) = plan
            && let Some(item) = p
                .items
                .iter()
                .find(|i| i.source.error.is_none() && i.width > 0)
        {
            return item.width.min(item.height);
        }
        if let Some(n) = self.number::<u32>("size") {
            return n;
        }
        if self.tool == VIDEO_CONCAT { 1080 } else { 720 }
    }

    pub fn effective_display(&self, key: &str, plan: Option<&ExecutionPlan>) -> EffectiveDisplay {
        let v = self.value(key);
        match key {
            "size" | "max-side" => {
                if let Ok(n) = v.parse::<u32>() {
                    return EffectiveDisplay::Value {
                        text: n.to_string(),
                        numeric: Some(f64::from(n)),
                    };
                }
                if v == "original" {
                    if self.tool == VIDEO_CONCAT
                        && let Some(p) = plan
                        && let (Some(w), Some(h)) =
                            (p.summary.canvas_width, p.summary.canvas_height)
                    {
                        let short = w.min(h);
                        return EffectiveDisplay::AutoLabeled {
                            text: t!("options.original_with_value", value = short),
                            numeric: Some(f64::from(short)),
                        };
                    }
                    return EffectiveDisplay::Original;
                }
                if self.tool == IMAGE_TO_PDF {
                    let Some(p) = plan else {
                        return EffectiveDisplay::AutoPending;
                    };
                    return match (p.summary.portrait_median, p.summary.landscape_median) {
                        (Some(port), Some(land)) if port != land => EffectiveDisplay::AutoLabeled {
                            text: t!("options.mixed_width", portrait = port, landscape = land),
                            numeric: Some(f64::from(port.max(land))),
                        },
                        (Some(n), _) | (_, Some(n)) => EffectiveDisplay::Value {
                            text: n.to_string(),
                            numeric: Some(f64::from(n)),
                        },
                        (None, None) => EffectiveDisplay::AutoPending,
                    };
                }
                if self.tool == VIDEO_COMPRESS {
                    return EffectiveDisplay::Value {
                        text: "720".into(),
                        numeric: Some(720.),
                    };
                }
                if self.tool == VIDEO_TO_WEBP {
                    return EffectiveDisplay::Value {
                        text: "1000".into(),
                        numeric: Some(1000.),
                    };
                }
                if self.tool == VIDEO_CONCAT {
                    if let Some(p) = plan
                        && let (Some(w), Some(h)) =
                            (p.summary.canvas_width, p.summary.canvas_height)
                    {
                        let short = w.min(h);
                        return EffectiveDisplay::Value {
                            text: short.to_string(),
                            numeric: Some(f64::from(short)),
                        };
                    }
                    return EffectiveDisplay::AutoPending;
                }
                EffectiveDisplay::AutoPending
            }
            "fps" => {
                if let Ok(n) = v.parse::<f64>() {
                    return EffectiveDisplay::Value {
                        text: format_fps(n),
                        numeric: Some(n),
                    };
                }
                if v == "original" {
                    return EffectiveDisplay::Original;
                }
                if self.tool == VIDEO_TO_WEBP {
                    return EffectiveDisplay::Value {
                        text: "15".into(),
                        numeric: Some(15.),
                    };
                }
                if self.tool == VIDEO_CONCAT {
                    if let Some(fps) = plan.and_then(|p| p.summary.canvas_fps) {
                        return EffectiveDisplay::Value {
                            text: format_fps(fps),
                            numeric: Some(fps),
                        };
                    }
                    return EffectiveDisplay::AutoPending;
                }
                EffectiveDisplay::AutoPending
            }
            "jpeg-quality" => {
                let n = v
                    .parse::<u8>()
                    .unwrap_or_else(|_| self.quality().select(image_to_pdf::JPEG_QUALITIES));
                EffectiveDisplay::Value {
                    text: n.to_string(),
                    numeric: Some(f64::from(n)),
                }
            }
            "webp-quality" => {
                let n = v
                    .parse::<u8>()
                    .unwrap_or_else(|_| self.quality().select(video_to_webp::WEBP_QUALITIES));
                EffectiveDisplay::Value {
                    text: n.to_string(),
                    numeric: Some(f64::from(n)),
                }
            }
            "qscale" => {
                let n = v
                    .parse::<u8>()
                    .unwrap_or_else(|_| self.quality().select(video::QSCALE_VALUES));
                EffectiveDisplay::Value {
                    text: n.to_string(),
                    numeric: Some(f64::from(n)),
                }
            }
            "crf" => {
                if let Ok(n) = v.parse::<u8>() {
                    return EffectiveDisplay::Value {
                        text: n.to_string(),
                        numeric: Some(f64::from(n)),
                    };
                }
                if self.is_overridden("bitrate") {
                    return EffectiveDisplay::Blank;
                }
                if let Some(p) = plan {
                    let crfs: Vec<u8> = p
                        .items
                        .iter()
                        .filter(|i| i.source.error.is_none())
                        .filter_map(|i| i.encoding.as_ref()?.crf)
                        .collect();
                    if let (Some(&lo), Some(&hi)) = (crfs.iter().min(), crfs.iter().max()) {
                        return if lo == hi {
                            EffectiveDisplay::Value {
                                text: lo.to_string(),
                                numeric: Some(f64::from(lo)),
                            }
                        } else {
                            EffectiveDisplay::AutoLabeled {
                                text: format!("{lo}–{hi}"),
                                numeric: Some(f64::from(crfs[0])),
                            }
                        };
                    }
                    if p.items.iter().any(|i| i.encoding.is_some()) {
                        return EffectiveDisplay::Blank;
                    }
                }
                let n = Encoding::baseline_crf(
                    self.value("codec"),
                    self.reference_edge(None),
                    self.quality(),
                );
                EffectiveDisplay::Value {
                    text: n.to_string(),
                    numeric: Some(f64::from(n)),
                }
            }
            "bitrate" => {
                if let Ok(n) = v.parse::<u32>() {
                    return EffectiveDisplay::Value {
                        text: n.to_string(),
                        numeric: Some(f64::from(n)),
                    };
                }
                if let Some(p) = plan {
                    let rates: Vec<u32> = p
                        .items
                        .iter()
                        .filter(|i| i.source.error.is_none())
                        .filter_map(|i| i.encoding.as_ref()?.bitrate_kbps)
                        .collect();
                    if let (Some(&lo), Some(&hi)) = (rates.iter().min(), rates.iter().max()) {
                        return if lo == hi {
                            EffectiveDisplay::Value {
                                text: lo.to_string(),
                                numeric: Some(f64::from(lo)),
                            }
                        } else {
                            EffectiveDisplay::AutoLabeled {
                                text: format!("{lo}–{hi}"),
                                numeric: Some(f64::from(rates[0])),
                            }
                        };
                    }
                }
                if self.value("encoder") != "auto"
                    && backend(self.value("encoder")) != Backend::Software
                {
                    let n = Encoding::baseline_bitrate(
                        self.value("codec"),
                        self.reference_edge(None),
                        self.quality(),
                    );
                    return EffectiveDisplay::Value {
                        text: n.to_string(),
                        numeric: Some(f64::from(n)),
                    };
                }
                EffectiveDisplay::Blank
            }
            "loop" => {
                let n = v.parse::<u32>().unwrap_or(0);
                EffectiveDisplay::Value {
                    text: n.to_string(),
                    numeric: Some(f64::from(n)),
                }
            }
            "orientation" => {
                if v == "auto"
                    && let Some(horizontal) = plan.and_then(|p| p.summary.concat_horizontal)
                {
                    let dir = tr(if horizontal {
                        "options.landscape"
                    } else {
                        "options.portrait"
                    });
                    return EffectiveDisplay::AutoLabeled {
                        text: t!("options.auto_with_value", value = dir),
                        numeric: None,
                    };
                }
                EffectiveDisplay::AutoPending
            }
            "encoder" => {
                if v == "auto"
                    && let Some(enc) = plan.map(|p| p.encoder.as_str()).filter(|e| !e.is_empty())
                {
                    return EffectiveDisplay::AutoLabeled {
                        text: t!("options.auto_with_value", value = enc),
                        numeric: None,
                    };
                }
                EffectiveDisplay::AutoPending
            }
            _ => EffectiveDisplay::AutoPending,
        }
    }

    pub(crate) fn number<T: std::str::FromStr>(&self, k: &str) -> Option<T> {
        self.value(k).parse().ok()
    }

    pub(crate) fn quality(&self) -> Quality {
        match self.value("quality") {
            "small" => Quality::Small,
            "high" => Quality::High,
            _ => Quality::Balanced,
        }
    }

    pub(crate) fn size(&self, key: &str) -> Size {
        match self.value(key) {
            "auto" => Size::Auto,
            "original" => Size::Original,
            n => Size::Pixels(n.parse().unwrap()),
        }
    }

    pub(crate) fn rate(&self) -> Rate {
        match self.value("fps") {
            "auto" => Rate::Auto,
            "original" => Rate::Original,
            n => Rate::Fps(n.parse().unwrap()),
        }
    }
}
