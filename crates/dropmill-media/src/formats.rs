use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Software,
    Nvenc,
    Qsv,
    Amf,
    VideoToolbox,
}
pub fn backend(name: &str) -> Backend {
    match name {
        "h264_nvenc" | "hevc_nvenc" => Backend::Nvenc,
        "h264_amf" | "hevc_amf" => Backend::Amf,
        "h264_qsv" | "hevc_qsv" => Backend::Qsv,
        "h264_videotoolbox" | "hevc_videotoolbox" => Backend::VideoToolbox,
        _ => Backend::Software,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Codec {
    pub id: &'static str,
    pub stream: &'static str,
    pub encoders: &'static [&'static str],
}
pub const H264: Codec = Codec {
    id: "h264",
    stream: "h264",
    encoders: &[
        "h264_amf",
        "h264_nvenc",
        "h264_qsv",
        "h264_videotoolbox",
        "libx264",
    ],
};
pub const H265: Codec = Codec {
    id: "h265",
    stream: "hevc",
    encoders: &[
        "hevc_amf",
        "hevc_nvenc",
        "hevc_qsv",
        "hevc_videotoolbox",
        "libx265",
    ],
};
pub const MPEG4: Codec = Codec {
    id: "mpeg4",
    stream: "mpeg4",
    encoders: &["mpeg4"],
};
pub const WEBP: Codec = Codec {
    id: "webp",
    stream: "webp",
    encoders: &["libwebp_anim", "libwebp"],
};
#[derive(Clone, Copy, Debug)]
pub struct Container {
    pub ext: &'static str,
    pub muxer: &'static str,
    pub codecs: &'static [Codec],
    pub audio: &'static str,
    fast_start: bool,
}
const MP4: Container = Container {
    ext: "mp4",
    muxer: "mp4",
    codecs: &[H264, H265],
    audio: "aac",
    fast_start: true,
};
pub const FORMATS: &[Container] = &[
    MP4,
    Container {
        ext: "mkv",
        muxer: "matroska",
        fast_start: false,
        ..MP4
    },
    Container {
        ext: "mov",
        muxer: "mov",
        ..MP4
    },
    Container {
        ext: "ts",
        muxer: "mpegts",
        fast_start: false,
        ..MP4
    },
    Container {
        ext: "avi",
        muxer: "avi",
        codecs: &[MPEG4],
        audio: "mp3",
        fast_start: false,
    },
];
pub const ANIMATION: Container = Container {
    ext: "webp",
    muxer: "webp",
    codecs: &[WEBP],
    audio: "none",
    fast_start: false,
};
pub fn container(ext: &str) -> Option<Container> {
    FORMATS.iter().find(|c| c.ext == ext).copied()
}
impl Container {
    pub fn mux(self, cmd: &mut Command, codec: Codec) {
        cmd.args(["-f", self.muxer]);
        if self.fast_start {
            cmd.args(["-movflags", "+faststart"]);
            if codec.id == "h265" {
                cmd.args(["-tag:v", "hvc1"]);
            }
        }
    }
    pub fn audio_encoder(self) -> &'static str {
        if self.audio == "mp3" {
            "libmp3lame"
        } else {
            self.audio
        }
    }
}
