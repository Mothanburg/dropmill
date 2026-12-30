use super::*;
use dropmill_media::run;
use std::{fs, io::Read};
#[derive(Debug)]
struct Animation {
    size: Size,
    rate: Rate,
    quality: u8,
    loops: u16,
    preset: String,
}
impl Recipe for Animation {
    fn execute(
        &self,
        p: &ExecutionPlan,
        i: usize,
        task: &Task,
        _: &Path,
        out: &mut tempfile::NamedTempFile,
    ) -> Result<()> {
        let _permit = dropmill_core::VIDEO.acquire(task, Some(i))?;
        task.phase(Some(i), Phase::Converting);
        let item = &p.items[i];
        let mut cmd = p.media.ffmpeg();
        cmd.arg("-i").arg(&item.source.input.path);
        let mut filter = format!(
            "scale={}:{}:flags=lanczos,setsar=1",
            item.width, item.height
        );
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
            &p.encoder,
            "-preset",
            &self.preset,
            "-lossless",
            "0",
            "-quality",
            &item.quality.unwrap().to_string(),
            "-compression_level",
            "6",
            "-loop",
            &self.loops.to_string(),
            "-threads",
            &threads().to_string(),
        ]);

        cmd.args(["-map_metadata", "-1", "-vf", &filter])
            .arg(out.path());
        run(
            cmd,
            task,
            item.source.info.as_ref().unwrap().seconds.map(|s| (i, s)),
            None,
        )?;
        task.phase(Some(i), Phase::Verifying);
        let path = out.path();
        let mut f = fs::File::open(path)?;
        let mut h = [0; 12];
        f.read_exact(&mut h)?;
        ensure!(
            &h[..4] == b"RIFF"
                && &h[8..] == b"WEBP"
                && u32::from_le_bytes(h[4..8].try_into()?) as u64 + 8 == f.metadata()?.len(),
            "WebP 校验失败"
        );
        Ok(())
    }
    fn plan(&self, p: &mut ExecutionPlan, t: &Task) -> Result<()> {
        t.phase(None, Phase::Checking);
        p.available = p.media.encoders(ANIMATION, WEBP, false, t)?;
        p.encoder = p.available[0].clone();
        let mut frames = 0u64;
        for item in &mut p.items {
            let Some(m) = &item.source.info else { continue };
            item.fps = match self.rate {
                Rate::Auto => Some(m.fps.unwrap_or(15.).min(15.)),
                Rate::Original => m.fps,
                Rate::Fps(n) => Some(n),
            };
            (item.width, item.height) = fit(
                m,
                match self.size {
                    Size::Pixels(n) => n,
                    Size::Original => u32::MAX,
                    _ => 1000,
                },
                true,
            );
            frames += (item.fps.unwrap_or(0.) * m.seconds.unwrap_or(0.)).round() as u64;
            item.quality = Some(self.quality);
            if m.seconds.unwrap_or(0.) > 30. || item.width.max(item.height) > 1600 {
                item.warning = Some("large_animation".into())
            }
        }
        p.hints.push(Hint(
            Label("预计帧数", "Estimated frames"),
            frames.to_string(),
        ));
        if matches!(self.size, Size::Auto) {
            p.hints.push(Hint(
                Label("默认长边上限", "Default edge cap"),
                "1000 px".into(),
            ));
        }
        if self.rate == Rate::Auto {
            p.hints.push(Hint(
                Label("默认帧率上限", "Default frame cap"),
                "15 fps".into(),
            ));
        }
        p.hints.push(Hint(
            Label("WebP 质量", "WebP quality"),
            self.quality.to_string(),
        ));
        video::dimensions(p);
        Ok(())
    }
}
use Column::{Duration, Fps, Frames, Name, OutputSize, Resolution};
pub const VIDEO_TO_WEBP: Tool = Tool(&Definition {
    id: "video-to-webp",
    title: Label("视频转 WebP", "Video to WebP"),
    description: Label("生成循环播放的 WebP 动图", "Make looping animated images"),
    action: Label("生成动图", "Create WebP"),
    icon: "image",
    model: ExecutionModel::Map,
    category: Category::Video,
    extension: "webp",
    input_spec: registry::VIDEO_INPUT,
    parameter_spec: &[
        Parameter::new("max-side", "长边上限", "Longest edge", Kind::Size, "auto"),
        Parameter::new("fps", "帧率", "Frame rate", Kind::Fps(true), "auto"),
        QUALITY,
        Parameter::new("loop", "循环次数", "Loops", Kind::Number(0, 65535), "0").advanced(),
        Parameter::new(
            "preset",
            "内容预设",
            "Content",
            Kind::Choice(&["default", "picture", "photo", "drawing", "icon", "text"]),
            "drawing",
        )
        .advanced(),
        Parameter::new(
            "webp-quality",
            "精确质量",
            "WebP quality",
            Kind::Number(1, 100),
            "auto",
        )
        .advanced(),
    ],
    table_spec: &[Name, Duration, OutputSize, Fps, Column::Status],
    optional: &[Resolution, Frames],
    compile: |s| {
        Ok(Arc::new(Animation {
            size: s.size("max-side"),
            rate: s.rate(),
            quality: s
                .number("webp-quality")
                .unwrap_or(s.quality().select([45, 60, 80])),
            loops: s.number("loop").unwrap(),
            preset: s.value("preset").into(),
        }))
    },
    result_summary: |_, _| String::new(),
});
