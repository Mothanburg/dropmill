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
        tracing::info!(task = task.id, tool = ?self.tool, "Starting execution");
        let run = |i: usize, slot: &mut Reservation, code: &mut ErrorCode| -> Result<PathBuf> {
            task.cancel.check()?;
            let range = if self.tool.map() {
                i..i + 1
            } else {
                0..self.items.len()
            };
            for n in range {
                let src = &self.items[n].source;
                if let Some(error) = &src.error {
                    *code = ErrorCode::ProbeFailed;
                    task.phase(Some(n), Phase::Failed);
                    anyhow::bail!("{} {error}", src.input.path.display());
                }
            }
            *code = ErrorCode::OutputFailed;
            let mut tmp = slot.temporary()?;
            *code = ErrorCode::ProcessingFailed;
            self.recipe
                .execute(self, i, task, workspace.path(), &mut tmp)?;
            task.phase(self.tool.map().then_some(i), Phase::Committing);
            *code = ErrorCode::OutputFailed;
            slot.commit(tmp, &task.cancel)
        };
        let job = |(index, slot): (usize, &mut Reservation)| {
            let mut code = ErrorCode::ProcessingFailed;
            let result = match run(index, slot, &mut code) {
                Ok(output) => {
                    let bytes = fs::metadata(&output).map_or(0, |m| m.len());
                    let message =
                        (self.tool.0.result_summary)(self.items[index].source.input.bytes, bytes);
                    Outcome {
                        index,
                        status: Status::Success,
                        error_code: None,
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
                    error_code: Some(if task.cancel.stopped() {
                        ErrorCode::Cancelled
                    } else {
                        code
                    }),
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
