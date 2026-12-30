use super::*;
use anyhow::Context;
use dropmill_i18n::{t, tr};
use dropmill_media::run;
use std::process::Command;

pub const QSCALE_VALUES: [u8; 3] = [9, 5, 2];

pub const FORMAT: Parameter = Parameter::new("format", "params.format", Kind::Format, "mp4");
pub const AUDIO: Parameter = Parameter::new("audio", "params.audio", Kind::Audio, "aac").advanced();
pub const ENCODER: Parameter =
    Parameter::new("encoder", "params.encoder", Kind::Encoder, "auto").advanced();
pub const SPEED: Parameter = Parameter::new(
    "preset",
    "params.speed",
    Kind::Choice(&[
        "ultrafast",
        "superfast",
        "veryfast",
        "faster",
        "fast",
        "medium",
        "slow",
        "slower",
        "veryslow",
    ]),
    "medium",
)
.advanced();
pub const CRF: Parameter =
    Parameter::new("crf", "params.crf", Kind::Number(0, 51), "auto").advanced();
pub const QSCALE: Parameter =
    Parameter::new("qscale", "params.qscale", Kind::Number(1, 31), "auto").advanced();
pub const BITRATE: Parameter = Parameter::new(
    "bitrate",
    "params.bitrate",
    Kind::Number(1, 1000000),
    "auto",
)
.advanced();

pub const fn codec(default: &'static str) -> Parameter {
    Parameter::new("codec", "params.codec", Kind::Codec, default)
}

#[derive(Debug)]
pub struct VideoOptions {
    pub format: Container,
    pub codec: Codec,
    pub encoder: String,
    pub audio: bool,
    crf: Option<u8>,
    qscale: Option<u8>,
    bitrate: Option<u32>,
    preset: String,
    pub quality: Quality,
    rate: Rate,
}

impl VideoOptions {
    pub fn new(s: &Settings) -> Result<Self> {
        let format = container(s.extension()).with_context(|| tr("errors.invalid_container"))?;
        let codec = *format
            .codecs
            .iter()
            .find(|v| v.id == s.value("codec"))
            .with_context(|| tr("errors.incompatible_codec"))?;
        let v = Self {
            format,
            codec,
            encoder: s.value("encoder").into(),
            audio: s.value("audio") != "none",
            crf: s.number("crf"),
            qscale: s.number("qscale"),
            bitrate: s.number("bitrate"),
            preset: s.value("preset").into(),
            quality: s.quality(),
            rate: s.rate(),
        };
        ensure!(
            [v.crf.is_some(), v.bitrate.is_some(), v.qscale.is_some()]
                .into_iter()
                .filter(|v| *v)
                .count()
                <= 1,
            "{}",
            tr("errors.rate_control_exclusive")
        );
        let mpeg = codec.id == "mpeg4";
        ensure!(
            mpeg || v.qscale.is_none(),
            "{}",
            tr("errors.qscale_requires_mpeg4")
        );
        ensure!(
            (!mpeg && backend(&v.encoder) == Backend::Software)
                || (v.crf.is_none() && !s.values.contains_key("preset")),
            "{}",
            tr("errors.crf_preset_requires_sw")
        );
        Ok(v)
    }

    pub fn prepare(&self, p: &mut ExecutionPlan, t: &Task) -> Result<()> {
        t.phase(None, Phase::Checking);
        p.available = p.media.encoders(self.format, self.codec, self.audio, t)?;
        p.encoder = p
            .available
            .iter()
            .find(|n| {
                if self.encoder == "auto" {
                    (self.crf.is_none() && self.preset == "medium")
                        || backend(n) == Backend::Software
                } else {
                    **n == self.encoder
                }
            })
            .with_context(|| {
                t!(
                    "errors.encoder_unavailable",
                    encoder = self.encoder.as_str()
                )
            })?
            .clone();
        Ok(())
    }

    // An advertised hardware encoder may reject a real source's dimensions or
    // lose its device after preflight. Keep retries inside the same reservation.
    pub fn with_fallback(
        &self,
        p: &ExecutionPlan,
        t: &Task,
        run: impl Fn(&str) -> Result<()>,
    ) -> Result<()> {
        match run(&p.encoder) {
            Err(err)
                if self.encoder == "auto"
                    && backend(&p.encoder) != Backend::Software
                    && !t.cancel.stopped() =>
            {
                let Some(software) = p.available.iter().find(|e| backend(e) == Backend::Software)
                else {
                    return Err(err);
                };
                tracing::warn!(task = t.id, encoder = %p.encoder, "{err:#}; retrying with {software}");
                run(software)
            }
            result => result,
        }
    }

    pub fn configure(&self, item: &mut Item, encoder: &str) {
        item.encoding = Some(Encoding::recommend(
            self,
            encoder,
            item.width.min(item.height),
            item.fps,
            self.quality,
        ));
        if item.source.info.as_ref().is_some_and(|m| m.hdr) {
            item.warning = Some("hdr".into());
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Encoding {
    pub qscale: Option<u8>,
    pub gop: u32,
    pub crf: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub maxrate_kbps: Option<u32>,
}

impl Encoding {
    fn tier(edge: u32) -> (u32, u32, u8) {
        match edge {
            ..=360 => (300, 450, 28),
            361..=480 => (450, 700, 28),
            481..=720 => (900, 1400, 26),
            721..=1080 => (1800, 2800, 24),
            1081..=1440 => (3200, 5000, 22),
            _ => (6000, 9000, 20),
        }
    }

    pub fn baseline_crf(codec_id: &str, edge: u32, quality: Quality) -> u8 {
        let (_, _, crf) = Self::tier(edge);
        let balanced = if codec_id == "h264" { crf - 4 } else { crf };
        quality.select([balanced + 4, balanced, balanced - 4])
    }

    pub fn baseline_bitrate(codec_id: &str, edge: u32, quality: Quality) -> u32 {
        let (bitrate, _, _) = Self::tier(edge);
        let factor = quality.select([0.7, 1., 1.5]) * if codec_id == "h264" { 1.5 } else { 1. };
        (bitrate as f64 * factor) as u32
    }

    pub(super) fn recommend(
        v: &VideoOptions,
        encoder: &str,
        edge: u32,
        fps: Option<f64>,
        quality: Quality,
    ) -> Self {
        let (bitrate, maxrate, _) = Self::tier(edge);
        let gop = (fps.unwrap_or(30.) * 8.).round().max(48.) as u32;
        let h264 = v.codec.id == "h264";
        let factor = quality.select([0.7, 1., 1.5]) * if h264 { 1.5 } else { 1. };
        let rate = backend(encoder) != Backend::Software || v.bitrate.is_some();
        let mpeg = v.codec.id == "mpeg4";
        let q = v
            .crf
            .unwrap_or_else(|| Self::baseline_crf(v.codec.id, edge, quality));
        Self {
            gop,
            crf: (!rate && !mpeg).then_some(q),
            qscale: (mpeg && !rate).then_some(v.qscale.unwrap_or(quality.select(QSCALE_VALUES))),
            bitrate_kbps: v
                .bitrate
                .or_else(|| rate.then_some((bitrate as f64 * factor) as u32)),
            maxrate_kbps: v
                .bitrate
                .map(|b| b * 2)
                .or_else(|| rate.then_some((maxrate as f64 * factor) as u32)),
        }
    }
}

fn encode(cmd: &mut Command, v: &VideoOptions, encoder: &str, params: &Encoding) {
    cmd.args([
        "-c:v",
        encoder,
        "-g",
        &params.gop.to_string(),
        "-pix_fmt",
        "yuv420p",
        "-threads",
        &threads().to_string(),
    ]);
    if backend(encoder) == Backend::Software && v.codec.id != "mpeg4" {
        cmd.args(["-preset", &v.preset]);
        if v.codec.id == "h265" {
            cmd.args([
                "-x265-params",
                &format!("pools={}:log-level=error", threads()),
            ]);
        }
    }
    if let Some(q) = params.qscale {
        cmd.args(["-q:v", &q.to_string()]);
    } else if let Some(q) = params.crf {
        cmd.args(["-crf", &q.to_string()]);
    } else {
        let bitrate = params.bitrate_kbps.unwrap();
        let maxrate = params.maxrate_kbps.unwrap();
        let kb = |n: u32| format!("{n}k");
        if backend(encoder) == Backend::Amf {
            cmd.args([
                "-usage",
                "transcoding",
                "-quality",
                "quality",
                "-rc",
                "vbr_peak",
            ]);
        }
        if backend(encoder) == Backend::Nvenc {
            cmd.args(["-preset", "p4", "-tune", "hq", "-rc", "vbr"]);
        }
        cmd.args([
            "-b:v",
            &kb(bitrate),
            "-maxrate",
            &kb(maxrate),
            "-bufsize",
            &kb(maxrate * 2),
        ]);
    }
}

impl ExecutionPlan {
    pub(super) fn transcode(
        &self,
        v: &VideoOptions,
        encoder: &str,
        merge: bool,
        i: usize,
        task: &Task,
        path: &Path,
    ) -> Result<()> {
        let item = &self.items[i];
        let info = item.source.info.as_ref().unwrap();
        let _gpu = if backend(encoder) != Backend::Software {
            Some(HARDWARE.acquire(task, Some(i))?)
        } else {
            None
        };
        let _slot = dropmill_core::VIDEO.acquire(task, Some(i))?;

        task.phase(
            Some(i),
            if merge {
                Phase::Normalizing
            } else {
                Phase::Converting
            },
        );
        let mut cmd = self.media.ffmpeg();
        cmd.arg("-i").arg(&item.source.input.path);
        let (w, h) = (item.width, item.height);
        let mut filter = format!("scale={w}:{h}:flags=lanczos,setsar=1");
        if merge {
            // The probe already accounts for rotation and non-square source pixels.
            let scale = (w as f64 / info.width as f64).min(h as f64 / info.height as f64);
            let fit = |n: u32| even((n as f64 * scale).round() as u32);
            filter = format!(
                "scale={}:{},setsar=1,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,format=yuv420p,fps={}",
                fit(info.width),
                fit(info.height),
                item.fps.unwrap()
            );
            if v.audio && !info.audio {
                cmd.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"]);
            }
        } else if let Rate::Fps(f) = v.rate {
            filter.push_str(&format!(",fps={f}"));
        }
        cmd.args(["-map", "0:V:0"]);
        if !v.audio {
            cmd.arg("-an");
        } else if merge {
            cmd.args([
                "-map",
                if info.audio { "0:a:0" } else { "1:a:0" },
                "-af",
                "aresample=48000:async=1:first_pts=0,apad",
                "-ar",
                "48000",
                "-ac",
                "2",
                "-c:a",
                "flac",
                "-sample_fmt",
                "s16",
                "-shortest",
            ]);
        } else {
            cmd.args([
                "-map",
                "0:a:0?",
                "-c:a",
                v.format.audio_encoder(),
                "-b:a",
                "160k",
            ]);
        }
        let params = Encoding::recommend(v, encoder, w.min(h), item.fps, v.quality);
        encode(&mut cmd, v, encoder, &params);
        if !merge {
            v.format.mux(&mut cmd, v.codec);
        }
        cmd.args(["-map_metadata", "-1", "-map_chapters", "-1", "-vf", &filter])
            .arg(path);
        run(cmd, task, info.seconds.map(|s| (i, s)), None)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_fallback_is_automatic_only() {
        let mut s = Settings::new(VIDEO_CONCAT);
        let p = ExecutionPlan {
            tool: VIDEO_CONCAT,
            options: Default::default(),
            recipe: s.validate().unwrap(),
            summary: PlanSummary::default(),
            jobs: 1,
            media: Media::default(),
            available: vec!["h264_nvenc".into(), "libx264".into()],
            encoder: "h264_nvenc".into(),
            items: vec![],
            outputs: vec![],
            bases: vec![],
        };
        let run = |name: &str| {
            ensure!(name == "libx264", "device lost");
            Ok(())
        };
        let task = Task::new(|_| {});
        let auto = VideoOptions::new(&s).unwrap();
        auto.with_fallback(&p, &task, run).unwrap();
        s.change("encoder", "h264_nvenc").unwrap();
        assert!(
            VideoOptions::new(&s)
                .unwrap()
                .with_fallback(&p, &task, run)
                .is_err()
        );
        task.cancel.stop();
        assert!(auto.with_fallback(&p, &task, run).is_err());
    }
}
