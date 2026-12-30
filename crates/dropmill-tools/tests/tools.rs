use dropmill_core::*;
use dropmill_media::{self as media, Info};
use dropmill_tools::*;
use image::{RgbImage, Rgba, RgbaImage};
use std::fs;
fn pdf(inputs: &Inputs, s: &Settings) -> ExecutionPlan {
    let t = Task::new(|_| {});
    plan(inputs, &probe(&inputs.files, s, &t).unwrap(), s, &t).unwrap()
}
#[test]
fn pdf_order_manual_quality_and_concurrent_commits() {
    let d = tempfile::tempdir().unwrap();
    for (name, w, h) in [
        ("2", 100, 200),
        ("10", 1, 2),
        ("3", 200, 300),
        ("1", 300, 200),
    ] {
        RgbImage::new(w, h)
            .save(d.path().join(format!("{name}.png")))
            .unwrap()
    }
    let mut inputs = Inputs::default();
    inputs
        .append(
            &[d.path().into()],
            &["png"],
            false,
            true,
            &Cancel::default(),
        )
        .unwrap();
    let mut s = Settings::new(Tool::Im2pdf);
    let p = pdf(&inputs, &s);
    assert_eq!(
        p.items.iter().map(|i| i.width).collect::<Vec<_>>(),
        [300, 100, 100, 100]
    );
    assert_eq!(p.items[0].quality, Some(75));
    s.size = Size::Pixels(720);
    s.quality = Quality::High;
    let manual = pdf(&inputs, &s);
    assert_eq!(manual.items[3].width, 720);
    assert_eq!(manual.items[0].quality, Some(88));
    let result = std::thread::scope(|scope| {
        let execute = || {
            p.execute(&Task::new(|_| {}))
                .unwrap()
                .results
                .remove(0)
                .output
                .unwrap()
        };
        let a = scope.spawn(execute);
        let b = execute();
        (a.join().unwrap(), b)
    });
    assert_ne!(result.0, result.1);
    for path in [result.0, result.1] {
        let data = fs::read(path).unwrap();
        assert!(data.starts_with(b"%PDF-"));
        assert!(String::from_utf8_lossy(&data).contains("/Count 4"))
    }
    fs::remove_file(&inputs.files[2].path).unwrap();
    let report = p.execute(&Task::new(|_| {})).unwrap();
    assert_eq!(report.status, Status::Failed);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 5);
}
#[test]
fn decoder_applies_exif_and_composites_white_without_upscaling() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("a.jpg");
    RgbImage::new(20, 10).save(&p).unwrap();
    let mut jpg = fs::read(&p).unwrap();
    jpg.splice(
        2..2,
        b"\xff\xe1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0"
            .iter()
            .copied(),
    );
    fs::write(&p, jpg).unwrap();
    let info = media::image_info(&p).unwrap();
    assert_eq!((info.width, info.height), (10, 20));
    let (_, w, h) = media::jpeg(&p, 100, 75).unwrap();
    assert_eq!((w, h), (10, 20));
    let p = d.path().join("透明.png");
    RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 0]))
        .save(&p)
        .unwrap();
    let (bytes, _, _) = media::jpeg(&p, 100, 75).unwrap();
    assert!(
        image::load_from_memory(&bytes)
            .unwrap()
            .to_rgb8()
            .get_pixel(0, 0)[0]
            > 250
    )
}
#[test]
fn rotation_fractional_rate_and_hdr() {
    let data=br#"{"streams":[{"codec_type":"video","width":1920,"height":1080,"avg_frame_rate":"0/0","r_frame_rate":"30000/1001","color_transfer":"smpte2084","side_data_list":[{"rotation":-90}]},{"codec_type":"audio"}],"format":{"duration":"1.5"}}"#;
    let Info {
        width,
        height,
        audio,
        hdr,
        fps,
        seconds,
        ..
    } = media::parse_probe(data).unwrap();
    assert_eq!((width, height), (1080, 1920));
    assert!(audio && hdr);
    assert_eq!(seconds, Some(1.5));
    assert!((fps.unwrap() - 29.97).abs() < 0.001)
}
