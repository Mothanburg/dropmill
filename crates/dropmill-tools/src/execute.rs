use super::*;
use std::fs;

#[derive(Debug, Serialize)]
pub struct Report {
    pub status: Status,
    pub results: Vec<Outcome>,
}
impl ExecutionPlan {
    pub fn execute(&self, task: &Task) -> Result<Report> {
        task.cancel.check()?;
        let mut slots = Reservation::reserve(&self.bases)?;
        let workspace = tempfile::Builder::new().prefix("dropmill-").tempdir()?;
        tracing::info!(task=task.id,tool=?self.tool,"开始执行");
        let run = |i: usize, slot: &mut Reservation| -> Result<PathBuf> {
            task.cancel.check()?;
            let range = if self.tool.map() {
                i..i + 1
            } else {
                0..self.items.len()
            };
            for n in range {
                let src = &self.items[n].source;
                if let Some(error) = &src.error {
                    task.phase(Some(n), "失败");
                    anyhow::bail!("{} {error}", src.input.path.display())
                }
            }
            let mut tmp = slot.temporary()?;
            match self.tool {
                Tool::Im2pdf => self.pdf(task, &mut tmp)?,
                Tool::Vcat => self.merge(task, workspace.path(), tmp.path())?,
                _ => self
                    .convert(i, task, tmp.path())
                    .with_context(|| self.items[i].source.input.path.display().to_string())?,
            }
            slot.commit(tmp, &task.cancel)
        };
        let job = |(index, slot): (usize, &mut Reservation)| {
            let result = match run(index, slot) {
                Ok(output) => {
                    let bytes = fs::metadata(&output).map_or(0, |m| m.len());
                    let mut message = String::new();
                    if self.tool == Tool::Vzip {
                        let before = self.items[index].source.input.bytes;
                        message = format!(
                            "{} → {} B ({:+.1}%)",
                            before,
                            bytes,
                            (bytes as f64 / before.max(1) as f64 - 1.) * 100.
                        );
                        if bytes > before {
                            message.insert_str(0, "⚠ 体积增加 ")
                        }
                    }
                    Outcome {
                        index,
                        status: Status::Success,
                        output: Some(output),
                        bytes,
                        message,
                    }
                }
                Err(e) => Outcome {
                    index,
                    status: if task.cancel.stopped() {
                        Status::Cancelled
                    } else {
                        Status::Failed
                    },
                    output: None,
                    bytes: 0,
                    message: format!("{e:#}"),
                },
            };
            task.emit(Event::Finished(result.clone()));
            result
        };
        let results: Vec<_> = if self.tool.map() {
            // Keep process waits off the shared CPU pool. Global gates bound actual FFmpeg concurrency.
            rayon::ThreadPoolBuilder::new()
                .num_threads(self.jobs.min(slots.len()))
                .build()?
                .install(|| slots.par_iter_mut().enumerate().map(job).collect())
        } else {
            vec![job((0, &mut slots[0]))]
        };
        let count = results
            .iter()
            .filter(|r| r.status == Status::Success)
            .count();
        let status = if count == results.len() {
            Status::Success
        } else if task.cancel.stopped() {
            Status::Cancelled
        } else if count == 0 {
            Status::Failed
        } else {
            Status::Partial
        };
        Ok(Report { status, results })
    }
}
