use super::*;
use dropmill_media::run;
use std::{fs, io::Read, path::Path, process::Command};

#[derive(Clone, Debug, Serialize)]
pub struct Encoding {
    pub gop: u32,
    pub crf: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub maxrate_kbps: Option<u32>,
}
impl Encoding {
    pub(super) fn recommend(
        v: &VideoOptions,
        encoder: &str,
        edge: u32,
        fps: Option<f64>,
        quality: Quality,
    ) -> Self {
        let (bitrate, maxrate, crf) = match edge {
            ..=360 => (300, 450, 28),
            361..=480 => (450, 700, 28),
            481..=720 => (900, 1400, 26),
            721..=1080 => (1800, 2800, 24),
            1081..=1440 => (3200, 5000, 22),
            _ => (6000, 9000, 20),
        };
        let gop = (fps.unwrap_or(30.) * 8.).round().max(48.) as u32;
        let h264 = v.codec == "h264";
        let factor = quality.select([0.7, 1., 1.5]) * if h264 { 1.5 } else { 1. };
        let hardware = !encoder.starts_with("lib");
        let balanced = if h264 { crf - 4 } else { crf };
        let q = v
            .crf
            .unwrap_or(quality.select([balanced + 4, balanced, balanced - 4]));
        Self {
            gop,
            crf: (!hardware).then_some(q),
            bitrate_kbps: hardware.then_some((bitrate as f64 * factor) as u32),
            maxrate_kbps: hardware.then_some((maxrate as f64 * factor) as u32),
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
    if let Some(q) = params.crf {
        cmd.args(["-preset", &v.preset, "-crf", &q.to_string()]);
        if v.codec == "h265" {
            cmd.args([
                "-x265-params",
                &format!("pools={}:log-level=error", threads()),
            ]);
        }
    } else {
        let bitrate = params.bitrate_kbps.unwrap();
        let maxrate = params.maxrate_kbps.unwrap();
        let kb = |n: u32| format!("{n}k");
        if encoder.ends_with("amf") {
            cmd.args([
                "-usage",
                "transcoding",
                "-quality",
                "quality",
                "-rc",
                "vbr_peak",
            ]);
        }
        if encoder.ends_with("nvenc") {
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
fn mux(cmd: &mut Command, v: &VideoOptions) {
    if v.format == "mp4" {
        cmd.args(["-movflags", "+faststart"]);
        if v.codec == "h265" {
            cmd.args(["-tag:v", "hvc1"]);
        }
    }
}
impl ExecutionPlan {
    fn transcode(&self, i: usize, task: &Task, path: &Path) -> Result<()> {
        let item = &self.items[i];
        let info = item.source.info.as_ref().unwrap();
        let _gpu = if !self.encoder.starts_with("lib") {
            Some(HARDWARE.acquire(task, Some(i))?)
        } else {
            None
        };
        let _slot = VIDEO.acquire(task, Some(i))?;
        let merge = self.tool == Tool::Vcat;
        task.phase(
            Some(i),
            if merge {
                "规范化片段"
            } else {
                "转换中"
            },
        );
        let mut cmd = self.media.ffmpeg();
        cmd.arg("-i").arg(&item.source.input.path);
        let (w, h) = (item.width, item.height);
        let mut filter = format!("scale={w}:{h}:flags=lanczos,setsar=1");
        match &self.options {
            ToolOptions::Webp { loops, preset, .. } => {
                if self.rate != Rate::Original
                    && let Some(fps) = item.fps
                {
                    filter.push_str(&format!(",fps={fps}"))
                }
                cmd.args([
                    "-map",
                    "0:V:0",
                    "-an",
                    "-c:v",
                    &self.encoder,
                    "-preset",
                    preset,
                    "-lossless",
                    "0",
                    "-quality",
                    &item.quality.unwrap().to_string(),
                    "-compression_level",
                    "6",
                    "-loop",
                    &loops.to_string(),
                    "-threads",
                    &threads().to_string(),
                ]);
            }
            ToolOptions::Compress(v) | ToolOptions::Merge { video: v, .. } => {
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
                } else if let Rate::Fps(f) = self.rate {
                    filter.push_str(&format!(",fps={f}"))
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
                    cmd.args(["-map", "0:a:0?", "-c:a", "aac", "-b:a", "160k"]);
                }
                encode(&mut cmd, v, &self.encoder, item.encoding.as_ref().unwrap());
                if !merge {
                    mux(&mut cmd, v)
                }
            }
            _ => unreachable!(),
        }
        cmd.args(["-map_metadata", "-1", "-map_chapters", "-1", "-vf", &filter])
            .arg(path);
        run(cmd, task, info.seconds.map(|s| (i, s)), None)?;
        Ok(())
    }
    pub(super) fn convert(&self, i: usize, task: &Task, path: &Path) -> Result<()> {
        self.transcode(i, task, path)?;
        task.phase(Some(i), "校验");
        match &self.options {
            ToolOptions::Webp { .. } => {
                let mut f = fs::File::open(path)?;
                let mut h = [0; 12];
                f.read_exact(&mut h)?;
                ensure!(
                    &h[..4] == b"RIFF"
                        && &h[8..] == b"WEBP"
                        && u32::from_le_bytes(h[4..8].try_into()?) as u64 + 8
                            == f.metadata()?.len(),
                    "WebP 校验失败"
                )
            }
            ToolOptions::Compress(v) => {
                let m = self.media.probe(path, task, Some(i))?;
                let item = &self.items[i];
                ensure!(
                    (m.width, m.height) == (item.width, item.height)
                        && m.audio == (v.audio && item.source.info.as_ref().unwrap().audio),
                    "输出尺寸或音轨不符"
                );
            }
            _ => unreachable!(),
        }
        Ok(())
    }
    pub(super) fn merge(&self, task: &Task, work: &Path, path: &Path) -> Result<()> {
        let ToolOptions::Merge { video: v, .. } = &self.options else {
            unreachable!()
        };
        let mut manifest = String::new();
        for (i, item) in self.items.iter().enumerate() {
            let name = format!("part{i:08}.mkv");
            self.transcode(i, task, &work.join(&name))
                .inspect_err(|_| task.phase(Some(i), "失败"))
                .with_context(|| item.source.input.path.display().to_string())?;
            manifest.push_str(&format!("file {name}\n"));
            task.emit(Event::Progress(i, 1.));
        }
        let list = work.join("list.txt");
        fs::write(&list, manifest)?;
        {
            let _permit = VIDEO.acquire(task, None)?;
            task.phase(None, "拼接");
            let mut cmd = self.media.ffmpeg();
            cmd.args(["-f", "concat", "-safe", "1", "-i"])
                .arg(list)
                .args(["-c:v", "copy"]);
            if v.audio {
                cmd.args(["-c:a", "aac", "-b:a", "192k"]);
            } else {
                cmd.arg("-an");
            }
            mux(&mut cmd, v);
            cmd.arg(path);
            run(cmd, task, None, None).context("合并失败")?;
        }
        task.phase(None, "校验合并结果");
        let m = self.media.probe(path, task, None)?;
        let first = &self.items[0];
        ensure!(
            (m.width, m.height) == (first.width, first.height)
                && m.audio == v.audio
                && m.codec == if v.codec == "h265" { "hevc" } else { "h264" },
            "合并视频流、画布或音轨不符"
        );
        let expected: Option<f64> = self
            .items
            .iter()
            .map(|i| i.source.info.as_ref()?.seconds)
            .sum();
        if let (Some(a), Some(b)) = (expected, m.seconds) {
            let tolerance = (self.items.len() as f64 * (0.12 + 1. / first.fps.unwrap())).max(0.5);
            ensure!(
                (a - b).abs() <= tolerance,
                "时长异常，预期 {a:.2}s 实际 {b:.2}s"
            )
        }
        Ok(())
    }
}
