use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand};
use dropmill_core::*;
use dropmill_tools::*;
use serde_json::json;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    name = "dropmill",
    version,
    about = "DropMill · 批量文件处理",
    after_help = "使用 dropmill <命令> --help 查看参数"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}
#[derive(Subcommand)]
enum Commands {
    /// 按输入顺序合成多页 PDF
    Im2pdf {
        #[command(flatten)]
        common: Common,
        #[arg(
            long,
            alias = "width",
            default_value = "auto",
            help = "显示宽度 auto / original / 像素"
        )]
        size: String,
        #[arg(long)]
        jpeg_quality: Option<u8>,
    },
    /// 视频压缩，每个输入生成一个视频
    Vzip {
        #[command(flatten)]
        common: Common,
        #[command(flatten)]
        map: Map,
        #[command(flatten)]
        video: Video,
    },
    /// 规范化画布和音频后按顺序拼接
    Vcat {
        #[command(flatten)]
        common: Common,
        #[command(flatten)]
        video: Video,
        #[arg(long,default_value="auto",value_parser=["auto","portrait","landscape"])]
        orientation: String,
    },
    /// 视频转 WebP 动图
    V2webp {
        #[command(flatten)]
        common: Common,
        #[command(flatten)]
        map: Map,
        #[arg(long, default_value = "auto", help = "长边 auto / original / 像素")]
        max_side: String,
        #[arg(long, default_value = "auto", help = "auto / original / 帧率")]
        fps: String,
        #[arg(long = "loop", default_value_t = 0, help = "循环次数，0 表示无限")]
        loops: u16,
        #[arg(long)]
        webp_quality: Option<u8>,
        #[arg(long, default_value = "drawing")]
        preset: String,
    },
}
#[derive(Args)]
struct Common {
    /// 输入文件或目录，显式路径按参数顺序
    paths: Vec<PathBuf>,
    #[arg(short, long, help = "合成文件或批处理输出目录")]
    output: Option<PathBuf>,
    #[arg(short, long)]
    recursive: bool,
    #[arg(long,default_value="listed",value_parser=["listed","name","path","modified"])]
    sort: String,
    #[arg(long)]
    reverse: bool,
    #[arg(long, help = "每行一个路径，- 从标准输入读取")]
    files_from: Option<PathBuf>,
    #[arg(short, long)]
    jobs: Option<usize>,
    #[arg(short = 'n', long, help = "预览计划，不写出文件")]
    dry_run: bool,
    #[arg(long)]
    json: bool,
    #[arg(long)]
    quiet: bool,
    #[arg(long,default_value="balanced",value_parser=["small","balanced","high"])]
    quality: String,
    #[arg(long, help = "包含 ffmpeg 和 ffprobe 的目录")]
    ffmpeg_dir: Option<PathBuf>,
}
#[derive(Args)]
struct Map {
    #[arg(long, help = "源旁默认 _processed，指定目录默认空")]
    suffix: Option<String>,
    #[arg(long, requires = "output")]
    preserve_dirs: bool,
}
#[derive(Args)]
struct Video {
    #[arg(long,value_parser=["mp4","mkv"])]
    format: Option<String>,
    #[arg(long,value_parser=["h264","h265"])]
    codec: Option<String>,
    #[arg(long, default_value = "auto", help = "短边 auto / original / 像素")]
    size: String,
    #[arg(long, default_value = "auto", help = "auto / original (压缩) / 帧率")]
    fps: String,
    #[arg(long, default_value = "auto")]
    encoder: String,
    #[arg(long)]
    no_audio: bool,
    #[arg(long, help = "软件编码质量 0–51")]
    crf: Option<u8>,
    #[arg(long, default_value = "medium")]
    preset: String,
}
impl Commands {
    fn common(&self) -> &Common {
        match self {
            Self::Im2pdf { common, .. }
            | Self::Vzip { common, .. }
            | Self::Vcat { common, .. }
            | Self::V2webp { common, .. } => common,
        }
    }
    fn settings(&self) -> Result<Settings> {
        let c = self.common();
        let (tool, size, fps, map, video) = match self {
            Self::Im2pdf { size, .. } => (Tool::Im2pdf, size, "auto", None, None),
            Self::V2webp {
                map, max_side, fps, ..
            } => (Tool::V2webp, max_side, fps.as_str(), Some(map), None),
            Self::Vzip { map, video, .. } => (
                Tool::Vzip,
                &video.size,
                video.fps.as_str(),
                Some(map),
                Some(video),
            ),
            Self::Vcat { video, .. } => (
                Tool::Vcat,
                &video.size,
                video.fps.as_str(),
                None,
                Some(video),
            ),
        };
        let mut s = Settings::new(tool);
        s.size = match size.as_str() {
            "auto" => Size::Auto,
            "original" => Size::Original,
            n => Size::Pixels(n.parse().context("无效尺寸")?),
        };
        s.rate = match fps {
            "auto" => Rate::Auto,
            "original" if tool != Tool::Vcat => Rate::Original,
            n => Rate::Fps(n.parse().context("无效帧率")?),
        };
        s.quality = match c.quality.as_str() {
            "high" => Quality::High,
            "small" => Quality::Small,
            _ => Quality::Balanced,
        };
        s.media.directory = c.ffmpeg_dir.clone();
        s.jobs = c.jobs.unwrap_or(s.jobs);
        if let Some(m) = map {
            s.output = Destination {
                dir: c.output.clone(),
                suffix: m.suffix.clone(),
                preserve: m.preserve_dirs,
                name: None,
            };
            ensure!(
                c.output.is_some() || m.suffix.as_ref().is_none_or(|v| valid_name(v)),
                "需要有效的非空后缀"
            )
        } else if let Some(p) = &c.output {
            s.output.dir = p
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .map(Path::to_owned)
                .or_else(|| Some(".".into()));
            s.output.name = Some(
                p.file_stem()
                    .and_then(|x| x.to_str())
                    .context("无效文件名")?
                    .into(),
            );
        }
        if let Some(v) = video {
            let options = match &mut s.options {
                ToolOptions::Merge { video, .. } | ToolOptions::Compress(video) => video,
                _ => unreachable!(),
            };
            let ext = c
                .output
                .as_deref()
                .filter(|_| !tool.map())
                .and_then(Path::extension)
                .and_then(|v| v.to_str());
            options.format = v
                .format
                .clone()
                .unwrap_or_else(|| ext.unwrap_or("mp4").to_lowercase());
            if let Some(codec) = &v.codec {
                options.codec = codec.clone()
            }
            options.audio = !v.no_audio;
            options.crf = v.crf;
            options.encoder = v.encoder.clone();
            options.preset = v.preset.clone();
        }
        if !tool.map()
            && let Some(ext) = c.output.as_deref().and_then(Path::extension)
        {
            ensure!(
                ext.eq_ignore_ascii_case(s.extension()),
                "文件扩展名与输出格式冲突"
            )
        }
        match self {
            Self::Im2pdf { jpeg_quality, .. } => {
                s.options = ToolOptions::Pdf {
                    jpeg: *jpeg_quality,
                }
            }
            Self::V2webp {
                webp_quality,
                loops,
                preset,
                ..
            } => {
                s.options = ToolOptions::Webp {
                    quality: *webp_quality,
                    loops: *loops,
                    preset: preset.clone(),
                }
            }
            Self::Vcat { orientation, .. } => {
                if let ToolOptions::Merge { portrait, .. } = &mut s.options {
                    *portrait = match orientation.as_str() {
                        "portrait" => Some(true),
                        "landscape" => Some(false),
                        _ => None,
                    }
                }
            }
            _ => {}
        }
        ensure!(
            !c.paths.is_empty() || c.files_from.is_some(),
            "请指定输入路径或 --files-from"
        );
        s.validate()?;
        Ok(s)
    }
}
fn run(c: &Common, s: Settings, task: &Task) -> Result<u8> {
    let mut paths = c.paths.clone();
    if let Some(p) = &c.files_from {
        let mut list = String::new();
        if p == Path::new("-") {
            std::io::stdin().read_to_string(&mut list)?;
        } else {
            list = std::fs::read_to_string(p)?
        }
        paths.extend(
            list.trim_start_matches('\u{feff}')
                .lines()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
        );
    }
    let mut inputs = Inputs::default();
    let extensions = s.tool().descriptor().extensions;
    let rejected = inputs.append(&paths, extensions, c.recursive, false, &task.cancel)?;
    for n in &rejected {
        if !c.quiet {
            eprintln!("{} · {}", n.path.display(), n.reason)
        }
    }
    ensure!(
        !inputs.files.is_empty(),
        "没有有效输入，支持 {}。{}",
        extensions.join(", "),
        rejected.first().map_or(String::new(), |n| format!(
            "{} {}",
            n.path.display(),
            n.reason
        ))
    );
    inputs.sort(match c.sort.as_str() {
        "name" => Sort::Name,
        "modified" => Sort::Modified,
        "path" => Sort::Path,
        _ => Sort::Listed,
    });
    if c.reverse {
        inputs.files.reverse()
    }
    let sources = probe(&inputs.files, &s, task)?;
    let plan = plan(&inputs, &sources, &s, task)?;
    for item in &plan.items {
        if !c.quiet
            && let Some(w) = &item.warning
        {
            eprintln!("{} · {w}", item.source.input.path.display())
        }
    }
    if c.dry_run {
        if c.json {
            println!("{}", json!({"plan":plan,"rejected":rejected}))
        } else {
            println!(
                "{} · {} · {:?} · {:?}",
                plan.tool.descriptor().id,
                plan.encoder,
                plan.quality,
                plan.options
            );
            for item in &plan.items {
                println!(
                    "{} → {}  {}×{}  {:?} fps  {}",
                    item.source.input.path.display(),
                    item.output.display(),
                    item.width,
                    item.height,
                    item.fps,
                    item.source.error.as_deref().unwrap_or("")
                )
            }
        }
        return Ok(if sources.iter().any(|s| s.error.is_some()) {
            1
        } else {
            0
        });
    }
    let report = plan.execute(task)?;
    if c.json {
        println!(
            "{}",
            json!({"status":report.status,"results":report.results,"plan":plan,"rejected":rejected})
        )
    } else {
        for r in &report.results {
            if let Some(p) = &r.output {
                println!("{}", p.display());
                if !c.quiet && !r.message.is_empty() {
                    eprintln!("{}", r.message)
                }
            } else {
                eprintln!("{}", r.message)
            }
        }
    }
    Ok(match report.status {
        Status::Success => 0,
        Status::Cancelled => 130,
        _ => 1,
    })
}
fn main() -> ExitCode {
    let args = match Cli::try_parse() {
        Ok(cli) => cli.command,
        Err(err) if err.use_stderr() && std::env::args_os().any(|a| a == "--json") => {
            println!("{}", json!({"error":err.to_string(),"code":2}));
            return ExitCode::from(2);
        }
        Err(err) => err.exit(),
    };
    let c = args.common();
    let quiet = c.quiet;
    let task = Task::new(move |e| {
        if !quiet {
            match e {
                Event::Phase(i, s) => eprintln!(
                    "{} {s}",
                    i.map_or(String::new(), |i| format!("[{}]", i + 1))
                ),
                Event::Progress(i, p) => eprintln!("[{}] {:.1}%", i + 1, p * 100.),
                Event::Finished(_) => {}
            }
        }
    });
    let cancel = task.cancel.clone();
    let error = |e: anyhow::Error, code: u8| {
        if c.json {
            println!("{}", json!({"error":format!("{e:#}"),"code":code}))
        } else {
            eprintln!("{e:#}")
        }
        ExitCode::from(code)
    };
    if let Err(e) = ctrlc::set_handler(move || cancel.stop()) {
        return error(e.into(), 1);
    }
    let s = match args.settings() {
        Ok(v) => v,
        Err(e) => return error(e, 2),
    };
    match run(c, s, &task) {
        Ok(code) => ExitCode::from(code),
        Err(e) => error(e, if task.cancel.stopped() { 130 } else { 1 }),
    }
}
