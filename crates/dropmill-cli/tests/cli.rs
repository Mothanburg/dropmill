use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
fn cli(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_dropmill"));
    c.current_dir(dir)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY");
    c
}
fn json(result: Output, code: i32) -> Value {
    assert_eq!(
        result.status.code(),
        Some(code),
        "{}\n{}",
        String::from_utf8_lossy(&result.stderr),
        String::from_utf8_lossy(&result.stdout)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}
#[test]
fn headless_dry_run_stdin_and_invalid_options() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    for file in ["1.png", "10.png", "2.png"] {
        image::RgbImage::new(3, 5).save(d.join(file)).unwrap();
    }
    let mut child = cli(d)
        .args([
            "image-to-pdf",
            "10.png",
            "--files-from",
            "-",
            "--reverse",
            "--json",
            "--dry-run",
            "-o",
            "new/book.pdf",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"1.png\n2.png\n10.png\n")
        .unwrap();
    let v = json(child.wait_with_output().unwrap(), 0);
    assert!(!d.join("new").exists());
    assert_eq!(v["rejected"].as_array().unwrap().len(), 1);
    let p = &v["plan"]["items"];
    for (i, file) in ["2.png", "1.png", "10.png"].into_iter().enumerate() {
        assert!(
            p[i]["source"]["input"]["path"]
                .as_str()
                .unwrap()
                .ends_with(file)
        );
    }
    json(
        cli(d)
            .args(["image-to-pdf", "1.png", "--size", "0", "--json"])
            .output()
            .unwrap(),
        2,
    );
    assert_eq!(
        cli(d)
            .args(["video-compress", "--unknown"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}
#[test]
fn complete_book_or_no_book() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let src = d.join("批次 ' #1");
    fs::create_dir(&src).unwrap();
    let pic = src.join("0.png");
    image::RgbImage::new(8, 6).save(&pic).unwrap();
    for i in 1..501 {
        fs::copy(&pic, src.join(format!("{i}.png"))).unwrap();
    }
    let v = json(
        cli(d)
            .args(["image-to-pdf", "批次 ' #1", "--json", "--quiet"])
            .output()
            .unwrap(),
        0,
    );
    let file = src.join("批次 ' #1.pdf");
    assert_eq!(v["status"], "success");
    let pdf = fs::read(file).unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("/Count 501"));
    fs::write(src.join("坏.png"), "corrupt").unwrap();
    json(
        cli(d)
            .args(["image-to-pdf", "批次 ' #1", "-o", "other.pdf", "--json"])
            .output()
            .unwrap(),
        1,
    );
    assert!(!d.join("other.pdf").exists());
}
#[test]
fn media_matrix_partial_failure_webp_and_mixed_concat() {
    if std::env::var_os("DROPMILL_MEDIA_TESTS").is_none() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    for (name, source, sound) in [
        ("a.mp4", "testsrc2=s=320x180:r=24:d=1", true),
        ("b.mkv", "testsrc2=s=180x320:r=10:d=1", false),
    ] {
        let mut c = Command::new("ffmpeg");
        c.current_dir(d)
            .args(["-loglevel", "error", "-f", "lavfi", "-i", source]);
        if sound {
            c.args(["-f", "lavfi", "-i", "sine=duration=1", "-c:a", "aac"]);
        }
        assert!(
            c.args(["-c:v", "libx264", name])
                .status()
                .unwrap()
                .success()
        );
    }
    fs::write(d.join("bad.mp4"), []).unwrap();
    let run = |args: &[&str], code| {
        json(
            cli(d)
                .args(args)
                .args(["--json", "--quiet"])
                .output()
                .unwrap(),
            code,
        )
    };
    for format in ["mp4", "mkv", "mov", "ts", "avi"] {
        for &codec in if format == "avi" {
            &["mpeg4"][..]
        } else {
            &["h264", "h265"][..]
        } {
            let v = run(
                &[
                    "video-compress",
                    "a.mp4",
                    "bad.mp4",
                    "--format",
                    format,
                    "--codec",
                    codec,
                ],
                1,
            );
            assert_eq!(v["status"], "partial");
            assert_eq!(v["results"][0]["status"], "success");
            assert_eq!(v["results"][1]["status"], "failed");
            let joined = run(
                &[
                    "video-concat",
                    "a.mp4",
                    "b.mkv",
                    "--format",
                    format,
                    "--codec",
                    codec,
                ],
                0,
            );
            for result in [&v, &joined] {
                let file = result["results"][0]["output"].as_str().unwrap();
                assert!(file.ends_with(format));
                let decode = Command::new("ffmpeg")
                    .args([
                        "-v",
                        "error",
                        "-xerror",
                        "-i",
                        file,
                        "-enc_time_base:v",
                        "demux",
                        "-f",
                        "null",
                        "-",
                    ])
                    .output()
                    .unwrap();
                assert!(
                    decode.status.success() && decode.stderr.is_empty(),
                    "{}",
                    String::from_utf8_lossy(&decode.stderr)
                );
                let probe = Command::new("ffprobe")
                    .args([
                        "-v",
                        "error",
                        "-select_streams",
                        "v:0",
                        "-show_entries",
                        "frame=best_effort_timestamp",
                        "-of",
                        "csv=p=0",
                        file,
                    ])
                    .output()
                    .unwrap();
                let times: Vec<i64> = String::from_utf8_lossy(&probe.stdout)
                    .lines()
                    .filter_map(|l| l.split(',').next()?.parse().ok())
                    .collect();
                assert!(
                    probe.status.success()
                        && times.len() >= 24
                        && times.windows(2).all(|w| w[0] < w[1]),
                    "{file}: {times:?}"
                );
            }
        }
    }
    let v = run(&["video-to-webp", "b.mkv", "--max-side", "160"], 0);
    assert_eq!(v["plan"]["items"][0]["fps"], 10.);
    let anim = fs::read(d.join("b_processed.webp")).unwrap();
    assert!(anim.windows(4).any(|x| x == b"ANIM"));
    for format in ["mp4", "mkv"] {
        let v = run(&["video-concat", "a.mp4", "b.mkv", "--format", format], 0);
        assert_eq!(v["plan"]["items"][0]["width"], 320);
        assert_eq!(v["plan"]["items"][1]["fps"], 24.);
    }
    let generate = |args: &[&str]| {
        assert!(
            Command::new("ffmpeg")
                .current_dir(d)
                .args(["-loglevel", "error"])
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    generate(&[
        "-display_rotation:v:0",
        "90",
        "-i",
        "a.mp4",
        "-c",
        "copy",
        "rotate.mp4",
    ]);
    generate(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=s=160x120:r=30:d=2",
        "-vf",
        "select='if(lt(t,1),not(mod(n,2)),1)'",
        "-fps_mode",
        "vfr",
        "vfr.mp4",
    ]);
    let v = run(
        &[
            "video-concat",
            "rotate.mp4",
            "b.mkv",
            "vfr.mp4",
            "--orientation",
            "portrait",
            "--codec",
            "h265",
            "--no-audio",
        ],
        0,
    );
    assert_eq!(v["plan"]["items"][0]["source"]["info"]["orientation"], 90);
    assert_eq!(v["plan"]["items"][0]["height"], 320);
    run(&["video-compress", "a.mp4", "--encoder", "missing"], 1);
    run(&["video-concat", "b.mkv", "bad.mp4", "-o", "broken.mp4"], 1);
    assert!(!d.join("broken.mp4").exists());
    assert!(!fs::read_dir(d).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".dropmill-")
    }));
}

#[cfg(unix)]
#[test]
fn interrupt_live_conversion_keeps_completed_item() {
    use std::io::{BufRead, BufReader};
    if std::env::var_os("DROPMILL_MEDIA_TESTS").is_none() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    assert!(
        Command::new("ffmpeg")
            .current_dir(d)
            .args([
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=320x180:r=24:d=1",
                "-c:v",
                "libx264",
                "short.mp4"
            ])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("ffmpeg")
            .current_dir(d)
            .args([
                "-loglevel",
                "error",
                "-stream_loop",
                "30",
                "-i",
                "short.mp4",
                "-c",
                "copy",
                "long.mp4"
            ])
            .status()
            .unwrap()
            .success()
    );
    let mut child = cli(d)
        .args([
            "video-compress",
            "short.mp4",
            "long.mp4",
            "--json",
            "--encoder",
            "libx265",
            "--preset",
            "slow",
            "-j",
            "1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut logs = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    loop {
        line.clear();
        assert!(
            logs.read_line(&mut line).unwrap() > 0,
            "no progress reported"
        );
        if line.starts_with("[2]") && line.contains('%') {
            break;
        }
    }
    assert!(
        Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
    let v = json(child.wait_with_output().unwrap(), 130);
    assert_eq!(v["status"], "cancelled");
    assert!(d.join("short_processed.mp4").exists());
    assert!(!d.join("long_processed.mp4").exists());
    assert_eq!(fs::read_dir(d).unwrap().count(), 3);
}

#[test]
fn generated_commands_validate_before_touching_media() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    for args in [
        &[
            "video-concat",
            "a.mp4",
            "--format",
            "avi",
            "--codec",
            "h264",
        ][..],
        &[
            "video-concat",
            "a.mp4",
            "--format",
            "mov",
            "-o",
            "merged.ts",
        ],
        &[
            "video-compress",
            "a.mp4",
            "--format",
            "avi",
            "--audio",
            "aac",
        ],
        &["video-compress", "a.mp4", "--bitrate", "800", "--crf", "16"],
        &["video-compress", "a.mp4", "--format", "avi", "--crf", "16"],
        &["video-to-webp", "a.mp4", "--fps", "NaN"],
        &["image-to-pdf", "page.png", "-o", "invalid.zip"],
    ] {
        let v = json(cli(dir).args(args).arg("--json").output().unwrap(), 2);
        assert_eq!(v["status"], "invalid_arguments");
    }
    let p = dir.join("a.png");
    image::RgbImage::new(5, 6).save(&p).unwrap();
    let v = json(
        cli(dir)
            .args(["image-to-pdf", "a.png", "-o", "book", "--json"])
            .output()
            .unwrap(),
        0,
    );
    assert_eq!(v["plan"]["tool"], "image-to-pdf");
    assert_eq!(v["plan"]["options"]["quality"], "balanced");
    assert!(dir.join("book.pdf").is_file());
}
