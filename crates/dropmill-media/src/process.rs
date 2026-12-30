use crate::{Media, formats::*};
use anyhow::{Context, Result, bail, ensure};
use dropmill_core::{Event, PROBES, Task, threads};
use dropmill_i18n::{t, tr};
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
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| t!("errors.cannot_launch_binary", bin = program.as_str()))?;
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
        } else if discard {
            std::io::copy(&mut reader, &mut std::io::sink())?;
        } else {
            reader.read_to_end(&mut data)?;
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
        .map_err(|_| anyhow::anyhow!("{}", tr("errors.read_process_output_failed")))??;
    task.cancel.check()?;
    ensure!(!expired, "{}", tr("errors.probe_timeout"));
    let status = status?;
    ensure!(status.success(), "{program} {status} {detail}");
    Ok(data)
}

type EncoderCache = HashMap<(PathBuf, String, String, String, bool), Vec<String>>;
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

    pub fn version(&self, bin: &str, task: &Task) -> Result<String> {
        let mut cmd = self.command(bin);
        cmd.arg("-version");
        let version = String::from_utf8_lossy(&run(cmd, task, None, Some(10))?)
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned();
        ensure!(
            version.contains(bin),
            "{}",
            t!("errors.invalid_executable", bin = bin)
        );
        Ok(version)
    }

    pub fn encoders(
        &self,
        format: Container,
        codec: Codec,
        audio: bool,
        task: &Task,
    ) -> Result<Vec<String>> {
        let cmd = self.command("ffmpeg");
        let exe = PathBuf::from(cmd.get_program());
        let path = if self.directory.is_some() {
            exe
        } else {
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .map(|d| d.join(&exe))
                .find(|p| p.is_file())
                .unwrap_or(exe)
        };
        let key = (
            path.canonicalize().unwrap_or(path),
            self.version("ffmpeg", task)?,
            format.ext.into(),
            codec.id.into(),
            audio,
        );
        if let Some(v) = CACHE.lock().unwrap().get(&key) {
            return Ok(v.clone());
        }
        let _slot = PROBES.acquire(task, None)?;
        let mut cmd = self.command("ffmpeg");
        cmd.args(["-hide_banner", "-encoders"]);
        let list = String::from_utf8_lossy(&run(cmd, task, None, Some(10))?).into_owned();
        let mut available = vec![];
        let work = tempfile::tempdir()?;
        for &name in codec.encoders {
            if !list
                .lines()
                .any(|s| s.split_whitespace().nth(1) == Some(name))
            {
                continue;
            }
            let _gpu = (backend(name) != Backend::Software)
                .then(|| dropmill_core::HARDWARE.acquire(task, None))
                .transpose()?;
            let mut sample = self.command("ffmpeg");
            sample.args([
                "-y",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=640x360:r=24:d=0.25",
            ]);
            if audio {
                sample.args([
                    "-f",
                    "lavfi",
                    "-i",
                    "anullsrc=r=48000:cl=stereo:d=0.25",
                    "-c:a",
                    format.audio_encoder(),
                ]);
            }
            sample.args(["-threads", "1", "-c:v", name]);
            if name == "libx265" {
                sample.args(["-x265-params", "pools=1:log-level=error"]);
            }
            format.mux(&mut sample, codec);
            let path = work.path().join(format!("sample.{}", format.ext));
            sample.arg(&path);
            let encoded = run(sample, task, None, Some(12)).is_ok();
            // ffprobe cannot reliably decode animated WebP. Check the RIFF
            // header here and verify its exact length on the final output.
            if encoded
                && if codec.id == WEBP.id {
                    std::fs::read(&path)
                        .is_ok_and(|b| b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP"))
                } else {
                    self.probe_in_slot(&path, task).is_ok_and(|m| {
                        m.codec == codec.stream
                            && m.audio == audio
                            && (!audio || m.audio_codec.as_deref() == Some(format.audio))
                    })
                }
            {
                available.push(name.to_owned());
            }
            task.cancel.check()?;
        }
        if available.is_empty() {
            bail!(
                "{}",
                t!(
                    "errors.no_usable_encoder",
                    format = format.ext,
                    codec = codec.id
                )
            );
        }
        CACHE.lock().unwrap().insert(key, available.clone());
        Ok(available)
    }
}
