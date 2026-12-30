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
            .unwrap();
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
    let mut s = Settings::new(IMAGE_TO_PDF);
    let p = pdf(&inputs, &s);
    assert_eq!(
        p.items.iter().map(|i| i.width).collect::<Vec<_>>(),
        [300, 100, 100, 100]
    );
    assert_eq!(p.items[0].quality, Some(75));
    s.change("size", "720").unwrap();
    s.change("quality", "high").unwrap();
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
        assert!(String::from_utf8_lossy(&data).contains("/Count 4"));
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
    );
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
    assert!((fps.unwrap() - 29.97).abs() < 0.001);
}

#[test]
fn format_linkage_preserves_compatible_choices_and_rejects_conflicts() {
    let mut s = Settings::new(VIDEO_CONCAT);
    s.change("codec", "h265").unwrap();
    s.change("audio", "none").unwrap();
    s.set_path(std::path::Path::new("movie.MOV"), true).unwrap();
    assert_eq!(s.extension(), "mov");
    assert_eq!(s.value("codec"), "h265");
    assert!(s.change("format", "avi").unwrap());
    assert_eq!(s.value("codec"), "mpeg4");
    assert_eq!(s.value("audio"), "none");
    assert!(s.change("crf", "20").is_err());
    s.change("qscale", "3").unwrap();
    assert!(s.change("format", "mkv").unwrap());
    assert_eq!(s.value("qscale"), "auto");
    assert!(s.set_path(std::path::Path::new("out.gif"), true).is_err());
    assert_eq!(s.extension(), "mkv");
    let mut pdf = Settings::new(IMAGE_TO_PDF);
    assert!(pdf.set_path(std::path::Path::new("out.mov"), true).is_err());
    assert!(pdf.change("jpeg-quality", "101").is_err());
    assert_eq!(pdf.value("jpeg-quality"), "auto");
}

#[test]
fn effective_display_and_quality_preset_linkage() {
    dropmill_i18n::set_language(dropmill_i18n::Language::En);

    // Image to PDF: JPEG quality tracks preset without inputs; manual edit deselects preset; preset clears override.
    let mut pdf = Settings::new(IMAGE_TO_PDF);
    assert_eq!(
        pdf.effective_display("size", None),
        EffectiveDisplay::AutoPending
    );
    assert_eq!(
        pdf.effective_display("jpeg-quality", None),
        EffectiveDisplay::Value {
            text: "75".into(),
            numeric: Some(75.)
        }
    );
    assert_eq!(pdf.effective_quality_preset(None), Some(Quality::Balanced));

    pdf.change("quality", "high").unwrap();
    assert_eq!(
        pdf.effective_display("jpeg-quality", None).numeric(),
        Some(88.)
    );
    pdf.change("jpeg-quality", "72").unwrap();
    assert_eq!(pdf.effective_quality_preset(None), None);
    pdf.change("quality", "small").unwrap();
    assert_eq!(pdf.value("jpeg-quality"), "auto");
    assert_eq!(
        pdf.effective_display("jpeg-quality", None).numeric(),
        Some(60.)
    );
    assert_eq!(pdf.effective_quality_preset(None), Some(Quality::Small));

    // Video compress: static edge cap 720, baseline CRF moves with quality & codec.
    let mut vc = Settings::new(VIDEO_COMPRESS);
    assert_eq!(vc.effective_display("size", None).numeric(), Some(720.));
    assert_eq!(vc.effective_display("crf", None).numeric(), Some(26.));
    vc.change("quality", "high").unwrap();
    assert_eq!(vc.effective_display("crf", None).numeric(), Some(22.));
    vc.change("codec", "h264").unwrap();
    assert_eq!(vc.effective_display("crf", None).numeric(), Some(18.));
    vc.change("crf", "19").unwrap();
    assert_eq!(vc.effective_quality_preset(None), None);
    vc.change("quality", "balanced").unwrap();
    assert_eq!(vc.value("crf"), "auto");
    assert_eq!(vc.effective_display("crf", None).numeric(), Some(22.));

    // Video to WebP: static caps 1000 & 15, quality 45/60/80.
    let webp = Settings::new(VIDEO_TO_WEBP);
    assert_eq!(
        webp.effective_display("max-side", None).numeric(),
        Some(1000.)
    );
    assert_eq!(webp.effective_display("fps", None).numeric(), Some(15.));
    assert_eq!(
        webp.effective_display("webp-quality", None).numeric(),
        Some(60.)
    );
}
