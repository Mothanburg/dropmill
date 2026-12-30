use super::*;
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
    pub label: Label,
    pub kind: Kind,
    pub default: &'static str,
    pub advanced: bool,
}
impl Parameter {
    pub const fn new(
        key: &'static str,
        zh: &'static str,
        en: &'static str,
        kind: Kind,
        default: &'static str,
    ) -> Self {
        Self {
            key,
            label: Label(zh, en),
            kind,
            default,
            advanced: false,
        }
    }
    pub const fn advanced(mut self) -> Self {
        self.advanced = true;
        self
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
        let mpeg = s.value("codec") == "mpeg4";
        match self.key {
            "qscale" => mpeg,
            "crf" | "preset" if s.field("encoder").is_some() => {
                !mpeg && backend(s.value("encoder")) == Backend::Software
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
            Kind::Encoder => ensure!(!v.is_empty(), "Empty encoder"),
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
    Parameter::new("quality", "质量", "Quality", Kind::Quality, "balanced");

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
    pub title: Label,
    pub icon: &'static str,
    pub description: Label,
    pub action: Label,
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
/// The only type erasure boundary. A recipe owns validated, tool-specific options.
pub trait Recipe: Send + Sync + std::fmt::Debug {
    fn recommend(&self, _sources: &[Source]) -> Vec<Hint> {
        vec![]
    }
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
#[derive(Debug, Clone)]
pub struct Hint(pub Label, pub String);
#[derive(Clone, Debug)]
pub struct Settings {
    pub tool: Tool,
    pub values: BTreeMap<&'static str, String>,
    pub output: Destination,
    pub jobs: usize,
    pub media: Media,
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
    pub fn extension(&self) -> &str {
        if self.field("format").is_some() {
            self.value("format")
        } else {
            self.tool.0.extension
        }
    }
    /// Interactive updates preserve compatible choices. Explicit CLI conflicts are validated unchanged.
    pub fn change(&mut self, key: &str, v: &str) -> Result<bool> {
        let mut next = self.clone();
        let f = self.field(key).context("Unknown parameter")?;
        next.values.insert(f.key, v.into());
        f.validate(&next)?;
        let mut adjusted = false;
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
        ensure!(!self.tool.map() && !path.is_dir(), "Expected a file path");
        let name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .filter(|n| valid_name(n))
            .context("Invalid file name")?;
        let mut adjusted = false;
        if let Some(ext) = path.extension() {
            let ext = ext.to_string_lossy().to_ascii_lowercase();
            if ext != self.extension() {
                ensure!(
                    self.field("format").is_some()
                        && (interactive || !self.values.contains_key("format")),
                    "Unexpected extension .{ext}"
                );
                if interactive {
                    adjusted = self.change("format", &ext)?;
                } else {
                    ensure!(container(&ext).is_some(), "Unsupported extension .{ext}");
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
