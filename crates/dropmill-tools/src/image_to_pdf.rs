use super::*;
use anyhow::Context;
use dropmill_i18n::tr;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref};
use std::io::Write;

pub const JPEG_QUALITIES: [u8; 3] = [60, 75, 88];

impl ExecutionPlan {
    pub(super) fn pdf(&self, task: &Task, file: &mut tempfile::NamedTempFile) -> Result<()> {
        let mut pdf = Pdf::new();
        let tree = Ref::new(2);
        let page_id = |i: usize| Ref::new(3 + i as i32 * 3);
        let name = Name(b"PageImage");
        pdf.catalog(Ref::new(1)).pages(tree);
        pdf.pages(tree)
            .kids((0..self.items.len()).map(page_id))
            .count(self.items.len() as i32);
        let batch = self.jobs.min(2);
        for (chunk, items) in self.items.chunks(batch).enumerate() {
            let pages = CPU.install(|| {
                items
                    .par_iter()
                    .enumerate()
                    .map(|(offset, item)| {
                        let idx = chunk * batch + offset;
                        let _slot = IMAGES.acquire(task, Some(idx))?;
                        task.phase(Some(idx), Phase::Rendering);
                        let path = &item.source.input.path;
                        let page = dropmill_media::jpeg(path, item.width, item.quality.unwrap())
                            .with_context(|| path.display().to_string());
                        if page.is_err() {
                            task.phase(Some(idx), Phase::Failed);
                        }
                        page.map(|data| (idx, data))
                    })
                    .collect::<Result<Vec<_>>>()
            })?;
            for (i, (data, w, h)) in pages {
                task.cancel.check()?;
                let item = &self.items[i];
                let (width, height) = (item.width as f32, item.height as f32);
                let image = Ref::new(4 + 3 * i as i32);
                let body = Ref::new(5 + 3 * i as i32);
                let mut page = pdf.page(page_id(i));
                page.parent(tree)
                    .media_box(Rect::new(0., 0., width, height))
                    .contents(body);
                page.resources().x_objects().pair(name, image);
                page.finish();
                let mut x = pdf.image_xobject(image, &data);
                x.filter(Filter::DctDecode);
                x.width(w as i32).height(h as i32).bits_per_component(8);
                x.color_space().device_rgb();
                x.finish();
                let mut c = Content::new();
                c.transform([width, 0., 0., height, 0., 0.]).x_object(name);
                pdf.stream(body, &c.finish());
                task.emit(Event::Progress(i, 1.));
            }
        }
        task.phase(None, Phase::Writing);
        let data = pdf.finish();
        file.write_all(&data)?;
        task.phase(None, Phase::Verifying);
        ensure!(
            data.starts_with(b"%PDF-")
                && data.windows(5).rev().take(8).any(|s| s == b"%%EOF")
                && file.as_file().metadata()?.len() == data.len() as u64,
            "{}",
            tr("errors.invalid_pdf")
        );
        Ok(())
    }
}

use Column::{Bytes, OutputSize, Page, Resolution};

pub const IMAGE_TO_PDF: Tool = Tool(&Definition {
    id: "image-to-pdf",
    title_key: "tools.image_to_pdf.title",
    description_key: "tools.image_to_pdf.description",
    action_key: "tools.image_to_pdf.action",
    icon: "file-text",
    model: ExecutionModel::Reduce,
    category: Category::Image,
    extension: "pdf",
    input_spec: InputSpec {
        extensions: IMAGES_EXT,
        probe: |f, _, _, _| dropmill_media::image_info(&f.path).map(Some),
        ffmpeg: false,
        preview: true,
    },
    parameter_spec: &[
        Parameter::new("size", "params.page_width", Kind::Size, "auto"),
        QUALITY,
        Parameter::new(
            "jpeg-quality",
            "params.jpeg_quality",
            Kind::Number(1, 100),
            "auto",
        )
        .advanced(),
    ],
    table_spec: &[Page, Column::Name, Resolution, Bytes, Column::Status],
    optional: &[OutputSize],
    compile: |s| {
        Ok(Arc::new(Book {
            width: s.size("size"),
            quality: s
                .number("jpeg-quality")
                .unwrap_or(s.quality().select(JPEG_QUALITIES)),
        }))
    },
    result_summary: |_, _| String::new(),
});

#[derive(Debug)]
struct Book {
    width: Size,
    quality: u8,
}

fn widths<'a>(info: impl Iterator<Item = &'a Info>) -> [Option<u32>; 2] {
    let mut groups = [vec![], vec![]];
    for m in info {
        groups[m.horizontal() as usize].push(m.width);
    }
    let [a, b] = groups;
    [
        median(a).map(|v| v.min(1440)),
        median(b).map(|v| v.min(2160)),
    ]
}

impl Recipe for Book {
    fn plan(&self, p: &mut ExecutionPlan, _: &Task) -> Result<()> {
        let sizes = widths(p.items.iter().filter_map(|i| i.source.info.as_ref()));
        p.summary.portrait_median = sizes[0];
        p.summary.landscape_median = sizes[1];
        for i in &mut p.items {
            let Some(m) = &i.source.info else { continue };
            i.width = match self.width {
                Size::Auto => sizes[m.horizontal() as usize].unwrap(),
                Size::Original => m.width,
                Size::Pixels(n) => n,
            };
            i.height = (m.height as f64 * i.width as f64 / m.width.max(1) as f64)
                .round()
                .max(1.) as u32;
            i.quality = Some(self.quality);
        }
        Ok(())
    }

    fn execute(
        &self,
        p: &ExecutionPlan,
        _: usize,
        t: &Task,
        _: &Path,
        out: &mut tempfile::NamedTempFile,
    ) -> Result<()> {
        p.pdf(t, out)
    }
}
