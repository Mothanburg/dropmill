use super::*;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref};
use std::io::Write;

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
                        task.phase(Some(idx), "渲染页面");
                        let path = &item.source.input.path;
                        let page = dropmill_media::jpeg(path, item.width, item.quality.unwrap())
                            .with_context(|| path.display().to_string());
                        if page.is_err() {
                            task.phase(Some(idx), "失败")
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
        task.phase(None, "写入 PDF");
        file.write_all(&pdf.finish())?;
        Ok(())
    }
}
