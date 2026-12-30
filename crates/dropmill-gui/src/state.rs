use super::*;
use anyhow::Result;
use dropmill_core::{Cancel, Event, Notice, Outcome, Task};
use dropmill_tools::{Report, Source, plan, probe_from};
use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::Instant,
};

#[derive(Default)]
pub struct Row {
    pub phase: String,
    pub progress: Option<f64>,
    pub result: Option<Outcome>,
    pub elapsed: f64,
}
impl Row {
    pub fn status(&self) -> Option<Status> {
        self.result.as_ref().map(|r| r.status)
    }
}
pub enum Action {
    Import(Vec<PathBuf>),
    Update,
    Run,
    Retry(Vec<usize>),
}
enum Message {
    Imported(Inputs, Vec<Notice>),
    Sources(Vec<Source>),
    Plan(Box<ExecutionPlan>),
    Event(Event),
    End(Result<Option<Report>, String>),
}
struct Worker {
    cancel: Cancel,
    rx: Receiver<Message>,
    indices: Vec<usize>,
    executing: bool,
    started: Instant,
}
pub struct Tab {
    pub id: usize,
    pub settings: Option<Settings>,
    pub inputs: Inputs,
    pub sources: Vec<Source>,
    pub plan: Option<Box<ExecutionPlan>>,
    pub rows: Vec<Row>,
    pub status: Option<Status>,
    pub message: String,
    pub notices: Vec<Notice>,
    pub phase: String,
    pub selected: BTreeSet<usize>,
    pub filter: usize,
    pub advanced: bool,
    pub collapsed: bool,
    pub recursive: bool,
    pub closing: bool,
    pub home: bool,
    pub beside: String,
    pub common: String,
    pub directory: Option<PathBuf>,
    pub highlight: usize,
    pending: VecDeque<Vec<PathBuf>>,
    worker: Option<Worker>,
}
impl Tab {
    pub fn new(id: usize) -> Self {
        Self {
            id,
            settings: None,
            inputs: Inputs::default(),
            sources: vec![],
            plan: None,
            rows: vec![],
            status: None,
            message: String::new(),
            notices: vec![],
            phase: String::new(),
            selected: BTreeSet::new(),
            filter: 0,
            advanced: false,
            collapsed: false,
            recursive: false,
            closing: false,
            home: false,
            beside: "_processed".into(),
            common: String::new(),
            directory: None,
            highlight: 0,
            pending: VecDeque::new(),
            worker: None,
        }
    }
    pub fn tool(&self) -> Option<Tool> {
        self.settings.as_ref().map(Settings::tool)
    }
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn running(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.executing)
    }
    pub fn cancel(&self) {
        if let Some(w) = &self.worker {
            w.cancel.stop()
        }
    }
    pub fn spin(&self) -> usize {
        self.worker.as_ref().map_or(0, |w| {
            ((w.started.elapsed().as_millis() / 160) % 4) as usize
        })
    }
    pub fn elapsed(&self) -> u64 {
        self.worker
            .as_ref()
            .map_or(0, |w| w.started.elapsed().as_secs())
    }
    pub fn fraction(&self) -> Option<f64> {
        if matches!(self.status, Some(Status::Cancelled | Status::Failed))
            || self.rows.is_empty()
            || !self
                .rows
                .iter()
                .any(|r| r.result.is_some() || r.progress.is_some())
        {
            return None;
        }
        Some(
            self.rows
                .iter()
                .map(|r| {
                    if r.result.is_some() {
                        1.
                    } else {
                        r.progress.unwrap_or(0.)
                    }
                })
                .sum::<f64>()
                / self.rows.len() as f64,
        )
    }
    pub fn reset_rows(&mut self) {
        let mut sec = 0.;
        self.rows = self
            .inputs
            .files
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let elapsed = sec;
                sec += self
                    .sources
                    .get(i)
                    .and_then(|s| s.info.as_ref()?.seconds)
                    .unwrap_or(0.);
                Row {
                    elapsed,
                    ..Row::default()
                }
            })
            .collect()
    }
    pub fn launch(&mut self, action: Action) {
        if self.busy() {
            if !self.running()
                && let Action::Import(paths) = action
            {
                self.pending.push_back(paths);
                self.message = format!("排队导入 {} 批", self.pending.len());
            }
            return;
        }
        let Some(settings) = self.settings.clone() else {
            return;
        };
        let executing = matches!(action, Action::Run | Action::Retry(_));
        let retry = matches!(action, Action::Retry(_));
        if executing && self.inputs.files.is_empty() {
            return;
        }
        if !retry {
            let mut cache: std::collections::HashMap<_, _> = self
                .sources
                .drain(..)
                .map(|s| (s.input.path.clone(), s))
                .collect();
            self.sources = self
                .inputs
                .files
                .iter()
                .map_while(|f| cache.remove(&f.path))
                .collect();
            self.reset_rows();
            self.filter = 0;
            self.plan = None;
        }
        self.status = None;
        self.message.clear();
        if self.inputs.files.is_empty() && !matches!(action, Action::Import(_)) {
            return;
        }
        self.phase = if executing {
            "准备执行"
        } else {
            "正在读取"
        }
        .into();
        let mut inputs = self.inputs.clone();
        let sources = self.sources.clone();
        let indices = if let Action::Retry(ids) = &action {
            for &i in ids {
                self.rows[i] = Row::default()
            }
            ids.clone()
        } else {
            vec![]
        };
        let selected = indices.clone();
        let (tx, rx) = mpsc::channel();
        let events = tx.clone();
        let task = Task::new(move |e| {
            let _ = events.send(Message::Event(e));
        });
        self.worker = Some(Worker {
            cancel: task.cancel.clone(),
            rx,
            indices,
            executing,
            started: Instant::now(),
        });
        let recursive = self.recursive;
        thread::spawn(move || {
            let work = || -> Result<Option<Report>> {
                if let Action::Import(paths) = action {
                    let notices = inputs.append(
                        &paths,
                        settings.tool().descriptor().extensions,
                        recursive,
                        true,
                        &task.cancel,
                    )?;
                    let _ = tx.send(Message::Imported(inputs.clone(), notices));
                }
                if inputs.files.is_empty() {
                    return Ok(None);
                }
                let mut all = if executing && !retry { vec![] } else { sources };
                if retry {
                    let files: Vec<_> = selected.iter().map(|&i| inputs.files[i].clone()).collect();
                    for (i, s) in selected
                        .iter()
                        .zip(probe_from(&files, &settings, &task, 0)?)
                    {
                        all[*i] = s;
                    }
                } else {
                    let cached = all.len();
                    all.extend(probe_from(
                        &inputs.files[cached..],
                        &settings,
                        &task,
                        cached,
                    )?);
                }
                let _ = tx.send(Message::Sources(all.clone()));
                let p = plan(&inputs, &all, &settings, &task)?;
                let _ = tx.send(Message::Plan(Box::new(p.clone())));
                let p = if retry { p.subset(&selected)? } else { p };
                if executing {
                    p.execute(&task).map(Some)
                } else {
                    Ok(None)
                }
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                .map_err(|_| "后台任务异常".to_string())
                .and_then(|r| r.map_err(|e| format!("{e:#}")));
            let _ = tx.send(Message::End(result));
        });
    }
    pub fn poll(&mut self) {
        let Some(w) = self.worker.take() else { return };
        let idx = |i: usize| w.indices.get(i).copied().unwrap_or(i);
        for msg in w.rx.try_iter() {
            match msg {
                Message::Imported(inputs, notices) => {
                    let added = inputs.files.len() - self.inputs.files.len();
                    self.message = format!("新增 {added} · 跳过 {}", notices.len());
                    if added == 0 {
                        self.message.push_str(&format!(
                            " · 支持 {}",
                            self.tool().unwrap().descriptor().extensions.join(" ")
                        ))
                    }
                    self.inputs = inputs;
                    self.notices = notices;
                    self.reset_rows();
                }
                Message::Sources(s) => {
                    self.sources = s;
                    if w.indices.is_empty() {
                        self.reset_rows();
                    }
                }
                Message::Plan(p) => self.plan = Some(p),
                Message::Event(e) => match e {
                    Event::Phase(None, s) => self.phase = s,
                    Event::Phase(Some(i), s) => {
                        if s != "失败" && s != "等待资源" {
                            self.phase = s.clone();
                        }
                        if let Some(r) = self.rows.get_mut(idx(i)) {
                            r.phase = s
                        }
                    }
                    Event::Progress(i, p) => {
                        if let Some(r) = self.rows.get_mut(idx(i)) {
                            r.progress = Some(p)
                        }
                    }
                    Event::Finished(r) => {
                        if self.tool().unwrap().map() {
                            let i = idx(r.index);
                            self.rows[i].result = Some(r)
                        } else {
                            self.message = r.message.clone();
                            for row in &mut self.rows {
                                if r.status != Status::Failed || row.phase == "失败" {
                                    row.result = Some(r.clone())
                                }
                            }
                        }
                    }
                },
                Message::End(result) => {
                    self.phase.clear();
                    match result {
                        Ok(Some(report)) => {
                            self.status = Some(
                                if report.status == Status::Success
                                    && self.rows.iter().any(|r| r.status() == Some(Status::Failed))
                                {
                                    Status::Partial
                                } else {
                                    report.status
                                },
                            );
                            if self.tool().unwrap().map() {
                                self.message = String::new()
                            }
                        }
                        Err(e) => {
                            self.message = e;
                            if w.executing {
                                self.status = Some(if w.cancel.stopped() {
                                    Status::Cancelled
                                } else {
                                    Status::Failed
                                })
                            }
                        }
                        _ => {}
                    }
                    for row in &mut self.rows {
                        if row.phase != "失败" {
                            row.phase.clear()
                        }
                    }
                    if w.cancel.stopped() {
                        self.pending.clear()
                    }
                    if let Some(paths) = self.pending.pop_front() {
                        self.launch(Action::Import(paths))
                    }
                    return;
                }
            }
        }
        self.worker = Some(w)
    }
    pub fn remove(&mut self, ids: &BTreeSet<usize>) {
        if self.busy() {
            return;
        }
        let mut n = 0;
        self.inputs.retain(|_| {
            n += 1;
            !ids.contains(&(n - 1))
        });
        self.selected.clear();
        self.launch(Action::Update)
    }
}
impl Drop for Tab {
    fn drop(&mut self) {
        self.cancel()
    }
}
