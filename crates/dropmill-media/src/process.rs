use crate::Media;
use anyhow::{Context, Result, bail, ensure};
use dropmill_core::{Event, PROBES, Task, threads};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{LazyLock, Mutex},
    thread,
    time::{Duration, Instant},
};

// Drain both pipes concurrently. The owner polls for cancellation even when the child is silent.
pub fn run(
    mut cmd: Command,
    task: &Task,
    progress: Option<(usize, f64)>,
    timeout: Option<u64>,
) -> Result<Vec<u8>> {
    task.cancel.check()?;
    let start = Instant::now();
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| {
            format!(
                "无法启动 {}，请检查 FFmpeg 安装目录",
                cmd.get_program().to_string_lossy()
            )
        })?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let task2 = task.clone();
    let discard = cmd.get_args().any(|arg| arg == "-progress") && progress.is_none();
    let stdout = thread::spawn(move || -> std::io::Result<Vec<u8>> {
        let mut data = vec![];
        let mut reader = BufReader::new(out);
        if let Some((idx, duration)) = progress {
            for line in reader.lines().map_while(Result::ok) {
                if let Some(t) = line
                    .strip_prefix("out_time_us=")
                    .and_then(|s| s.parse::<f64>().ok())
                {
                    task2.emit(Event::Progress(idx, (t / 1e6 / duration).clamp(0., 1.)));
                }
            }
        } else {
            if discard {
                std::io::copy(&mut reader, &mut std::io::sink())?;
            } else {
                reader.read_to_end(&mut data)?;
            }
        }
        Ok(data)
    });
    let stderr = thread::spawn(move || {
        let mut tail = vec![];
        for line in BufReader::new(err).split(b'\n').map_while(Result::ok) {
            if tail.len() == 6 {
                tail.remove(0);
            }
            tail.push(String::from_utf8_lossy(&line).into_owned());
        }
        tail.join("\n")
    });
    let mut expired = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(e);
            }
            _ => {}
        }
        expired = timeout.is_some_and(|s| start.elapsed().as_secs() >= s);
        if expired || task.cancel.stopped() {
            let _ = child.kill();
            break child.wait();
        }
        thread::sleep(Duration::from_millis(25));
    };
    let detail = stderr.join().unwrap_or_default();
    let data = stdout
        .join()
        .map_err(|_| anyhow::anyhow!("读取进程输出失败"))??;
    task.cancel.check()?;
    ensure!(!expired, "媒体探测超时");
    let status = status?;
    ensure!(
        status.success(),
        "{} {status} {detail}",
        cmd.get_program().to_string_lossy()
    );
    Ok(data)
}

type EncoderCache = HashMap<(PathBuf, String), Vec<String>>;
static CACHE: LazyLock<Mutex<EncoderCache>> = LazyLock::new(Default::default);
impl Media {
    pub fn command(&self, bin: &str) -> Command {
        let name = format!("{bin}{}", std::env::consts::EXE_SUFFIX);
        let mut cmd = Command::new(
            self.directory
                .as_ref()
                .map_or_else(|| PathBuf::from(&name), |p| p.join(&name)),
        );
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.args(["-v", "error"]);
        cmd
    }
    pub fn ffmpeg(&self) -> Command {
        let mut cmd = self.command("ffmpeg");
        cmd.args([
            "-nostdin",
            "-xerror",
            "-y",
            "-progress",
            "pipe:1",
            "-nostats",
            "-filter_threads",
            "1",
            "-threads",
            &threads().to_string(),
        ]);
        cmd
    }
    pub fn encoders(&self, codec: &str, task: &Task) -> Result<Vec<String>> {
        let key = (
            self.command("ffmpeg").get_program().into(),
            codec.to_owned(),
        );
        if let Some(v) = CACHE.lock().unwrap().get(&key) {
            return Ok(v.clone());
        }
        let _slot = PROBES.acquire(task, None)?;
        let mut cmd = self.command("ffmpeg");
        cmd.args(["-hide_banner", "-encoders"]);
        let list = String::from_utf8_lossy(&run(cmd, task, None, Some(10))?).into_owned();
        let mut candidates = vec![];
        if codec == "webp" {
            candidates.extend(["libwebp_anim".to_owned(), "libwebp".into()])
        } else {
            let prefix = if codec == "h265" { "hevc" } else { "h264" };
            let families: &[&str] = match std::env::consts::OS {
                "windows" => &["amf", "nvenc", "qsv"],
                "linux" => &["nvenc", "qsv"],
                "macos" => &["videotoolbox"],
                _ => &[],
            };
            candidates.extend(families.iter().map(|f| format!("{prefix}_{f}")));
            candidates.push(codec.replace('h', "libx"));
        }
        let mut available = vec![];
        for name in candidates {
            if !list
                .lines()
                .any(|s| s.split_whitespace().nth(1) == Some(&name))
            {
                continue;
            }
            let mut sample = self.command("ffmpeg");
            sample.args([
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=640x360:r=24",
                "-frames:v",
                "2",
                "-threads",
                "1",
                "-c:v",
                &name,
            ]);
            if name == "libx265" {
                sample.args(["-x265-params", "pools=1:log-level=error"]);
            }
            sample.args(["-f", "null", "-"]);
            if run(sample, task, None, Some(12)).is_ok() {
                available.push(name)
            }
            task.cancel.check()?;
        }
        if available.is_empty() {
            bail!("没有可用的 {codec} 编码器")
        }
        CACHE.lock().unwrap().insert(key, available.clone());
        Ok(available)
    }
}
