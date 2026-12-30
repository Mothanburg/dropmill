use super::*;
use anyhow::Result;
use dropmill_core::{Cancel, Event, Notice, Outcome, Phase, Task};
use dropmill_tools::{Report, Source, plan, probe_from};
use std::{
    ops::{Deref, DerefMut},
    sync::mpsc::{self, Receiver},
    thread,
    time::Instant,
};

#[derive(Default)]
pub struct Row {
    pub phase: Phase,
    pub progress: Option<f64>,
    pub result: Option<Outcome>,
}
#[derive(Default)]
pub struct TaskDocument {
    pub settings: Option<Settings>,
    pub inputs: Inputs,
    pub sources: Vec<Source>,
    pub plan: Option<Box<ExecutionPlan>>,
    pub revision: u64,
    pub modified: bool,
}
#[derive(Default)]
pub struct TaskReport {
    pub status: Option<Status>,
    pub artifact: Option<Outcome>,
    pub rows: Vec<Row>,
    pub message: String,
    pub elapsed: u64,
    pub bytes: u64,
    pub duration: f64,
    pub ok: usize,
    pub failed: usize,
    pub warnings: usize,
    pub delta: i128,
    pub progress: f64,
    pub read: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Pending,
    Active,
    Success,
    Warning,
    Failed,
    Cancelled,
}
#[derive(Default)]
pub struct FileTableState {
    pub visible: Vec<usize>,
    pub selected: BTreeSet<u64>,
    pub anchor: Option<u64>,
    pub cursor: Option<u64>,
    pub filter: Filter,
    pub extra: Vec<Column>,
    pub scroll: gpui_kit::UniformListScrollHandle,
}
pub enum Action {
    Import(Vec<PathBuf>),
    Update,
    Run,
    Retry(Vec<usize>),
    RetryBatch,
}
enum Message {
    Imported(Inputs, Vec<Notice>),
    Sources(Vec<Source>),
    Reused(usize),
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
    revision: u64,
}
#[derive(Default)]
pub struct TaskRunner {
    pending: VecDeque<Vec<PathBuf>>,
    worker: Option<Worker>,
    pub phase: Phase,
    refresh: bool,
    pub wake: Option<async_channel::Sender<()>>,
}
#[derive(Default)]
pub struct Tab {
    pub id: usize,
    pub doc: TaskDocument,
    pub report: TaskReport,
    pub table: FileTableState,
    pub runner: TaskRunner,
    pub inspector: InspectorState,
    pub notices: VecDeque<(usize, Vec<Notice>)>,
    pub recursive: bool,
    pub closing: bool,
    pub highlight: usize,
    pub query: String,
}
impl Deref for Tab {
    type Target = TaskDocument;
    fn deref(&self) -> &TaskDocument {
        &self.doc
    }
}
impl DerefMut for Tab {
    fn deref_mut(&mut self) -> &mut TaskDocument {
        &mut self.doc
    }
}
impl Tab {
    pub fn new(id: usize) -> Self {
        Self {
            id,
            inspector: InspectorState::initial(),
            ..Default::default()
        }
    }
    pub fn tool(&self) -> Option<Tool> {
        self.settings.as_ref().map(Settings::tool)
    }
    pub fn busy(&self) -> bool {
        self.runner.worker.is_some()
    }
    pub fn running(&self) -> bool {
        self.runner.worker.as_ref().is_some_and(|w| w.executing)
    }
    pub fn dirty(&self) -> bool {
        (!self.inspector.valid() || self.report.status != Some(Status::Success))
            && (self.modified
                || !self.inputs.files.is_empty()
                || self.busy()
                || !self.inspector.pending.is_empty())
    }
    pub fn cancel(&self) {
        if let Some(w) = &self.runner.worker {
            w.cancel.stop()
        }
    }
    pub fn elapsed(&self) -> u64 {
        self.runner
            .worker
            .as_ref()
            .map_or(self.report.elapsed, |w| w.started.elapsed().as_secs())
    }
    pub fn fraction(&self) -> Option<f64> {
        if self.report.status == Some(Status::Success) {
            return Some(1.);
        }
        if !self.running()
            || self.report.rows.is_empty()
            || !matches!(
                self.runner.phase,
                Phase::Rendering | Phase::Normalizing | Phase::Converting
            )
        {
            return None;
        }
        Some((self.report.progress / self.report.rows.len() as f64).min(0.99))
    }
    pub fn state(&self, i: usize) -> Filter {
        let row = &self.report.rows[i];
        if let Some(r) = &row.result {
            return match r.status {
                Status::Success => Filter::Success,
                Status::Cancelled => Filter::Cancelled,
                _ => Filter::Failed,
            };
        }
        if row.phase == Phase::Failed || self.sources.get(i).is_some_and(|s| s.error.is_some()) {
            return Filter::Failed;
        }
        if self.report.status == Some(Status::Success) && self.tool().is_some_and(|t| !t.map()) {
            return Filter::Success;
        }
        if self.report.status == Some(Status::Cancelled) {
            return Filter::Cancelled;
        }
        if row.phase != Phase::Idle {
            return Filter::Active;
        }
        if self
            .plan
            .as_ref()
            .is_some_and(|p| p.items[i].warning.is_some())
        {
            return Filter::Warning;
        }
        Filter::Pending
    }
    pub fn refresh(&mut self) {
        let mut visible = vec![];
        let (mut ok, mut failed, mut warnings, mut progress, mut delta) = (0, 0, 0, 0., 0i128);
        for (i, r) in self.report.rows.iter().enumerate() {
            let state = self.state(i);
            if self.table.filter == Filter::All || self.table.filter == state {
                visible.push(i)
            }
            match state {
                Filter::Success => ok += 1,
                Filter::Failed => failed += 1,
                Filter::Warning => warnings += 1,
                _ => {}
            }
            if let Some(out) = &r.result {
                if out.status == Status::Success {
                    delta += out.bytes as i128 - self.inputs.files[i].bytes as i128;
                }
                progress += 1.;
            } else {
                progress += r.progress.unwrap_or(0.)
            }
        }
        self.table.visible = visible;
        self.report.ok = ok;
        self.report.failed = failed;
        self.report.warnings = warnings;
        self.report.progress = progress;
        self.report.delta = delta;
    }
    pub fn filter(&mut self, f: Filter) {
        self.table.filter = f;
        self.table.selected.clear();
        self.table.anchor = None;
        self.table.cursor = None;
        self.refresh()
    }
    pub fn select_all(&mut self) {
        self.table.selected = self
            .table
            .visible
            .iter()
            .map(|&i| self.inputs.files[i].id)
            .collect();
    }
    pub fn select(&mut self, pos: usize, range: bool, toggle: bool) {
        let Some(&i) = self.table.visible.get(pos) else {
            return;
        };
        let id = self.inputs.files[i].id;
        self.table.cursor = Some(id);
        if !toggle {
            self.table.selected.clear()
        }
        if range
            && let Some(start) = self
                .table
                .visible
                .iter()
                .position(|&i| Some(self.inputs.files[i].id) == self.table.anchor)
        {
            for &n in &self.table.visible[start.min(pos)..=start.max(pos)] {
                self.table.selected.insert(self.doc.inputs.files[n].id);
            }
        } else {
            self.table.anchor = Some(id);
            if !self.table.selected.insert(id) {
                self.table.selected.remove(&id);
            }
        }
    }
    pub fn remove(&mut self, only: Option<u64>) {
        if self.busy() {
            return;
        }
        let ids: BTreeSet<_> = self
            .table
            .visible
            .iter()
            .map(|&i| self.inputs.files[i].id)
            .filter(|id| only.map_or_else(|| self.table.selected.contains(id), |one| one == *id))
            .collect();
        if ids.is_empty() {
            return;
        }
        self.inputs.retain(|f| !ids.contains(&f.id));
        self.table.selected.clear();
        self.launch(Action::Update)
    }
    pub fn reorder(&mut self, from: u64, to: u64) {
        if self.busy() || self.table.filter != Filter::All || from == to {
            return;
        }
        let pos = |id| self.inputs.files.iter().position(|f| f.id == id);
        if let (Some(a), Some(b)) = (pos(from), pos(to)) {
            let file = self.inputs.files.remove(a);
            self.inputs.files.insert(b, file);
            self.launch(Action::Update)
        }
    }
    pub fn can_run(&self) -> bool {
        !self.busy()
            && (self.plan.is_some() || self.report.status == Some(Status::Cancelled))
            && !self.inputs.files.is_empty()
            && self.inspector.valid()
            && self.tool().is_some_and(|t| {
                if t.map() {
                    self.report.failed < self.inputs.files.len() || self.report.status.is_some()
                } else {
                    self.sources.iter().all(|s| s.error.is_none())
                }
            })
    }
    fn reset(&mut self) {
        self.report = TaskReport {
            rows: (0..self.inputs.files.len())
                .map(|_| Row::default())
                .collect(),
            bytes: self.inputs.files.iter().map(|f| f.bytes).sum(),
            ..Default::default()
        };
        self.plan = None;
        self.sources.clear();
        self.refresh()
    }
    pub fn launch(&mut self, action: Action) {
        if self.busy() {
            if !self.running() {
                match action {
                    Action::Import(paths) => self.runner.pending.push_back(paths),
                    Action::Update => {
                        self.runner.refresh = true;
                        self.revision += 1
                    }
                    _ => {}
                }
            }
            return;
        }
        let Some(settings) = self.settings.clone() else {
            return;
        };
        let executing = matches!(action, Action::Run | Action::Retry(_) | Action::RetryBatch);
        let retry = matches!(action, Action::Retry(_));
        if executing
            && (!self.inspector.valid()
                || self.inputs.files.is_empty()
                || (matches!(action, Action::Run) && !self.can_run()))
        {
            return;
        }
        let mut inputs = self.inputs.clone();
        let mut cache: HashMap<_, _> = self
            .sources
            .iter()
            .map(|s| (s.input.id, s.clone()))
            .collect();
        self.revision += 1;
        let indices = if let Action::Retry(ids) = &action {
            if !settings.tool.map()
                || ids.is_empty()
                || ids.iter().any(|&i| i >= inputs.files.len())
            {
                return;
            }
            for &i in ids {
                self.report.rows[i] = Row::default();
            }
            ids.clone()
        } else {
            vec![]
        };
        if !retry {
            self.reset()
        }
        self.report.status = None;
        self.report.message.clear();
        self.report.read = 0;
        if inputs.files.is_empty() && !matches!(action, Action::Import(_)) {
            return;
        }
        self.runner.phase = if matches!(action, Action::Import(_)) {
            Phase::Scanning
        } else {
            Phase::Probing
        };
        let selected = indices.clone();
        let recursive = self.recursive;
        let (tx, rx) = mpsc::channel();
        let wake = self.runner.wake.clone();
        let send = move |msg| {
            let _ = tx.send(msg);
            if let Some(w) = &wake {
                let _ = w.try_send(());
            }
        };
        let events = send.clone();
        let task = Task::new(move |e| events(Message::Event(e)));
        self.runner.worker = Some(Worker {
            cancel: task.cancel.clone(),
            rx,
            indices,
            executing,
            started: Instant::now(),
            revision: self.revision,
        });
        thread::spawn(move || {
            let work = || -> Result<Option<Report>> {
                if let Action::Import(paths) = action {
                    let notices = inputs.append(
                        &paths,
                        settings.tool.0.input_spec.extensions,
                        recursive,
                        true,
                        &task.cancel,
                    )?;
                    send(Message::Imported(inputs.clone(), notices));
                }
                if inputs.files.is_empty() {
                    return Ok(None);
                }
                let mut missing = vec![];
                let mut map = vec![];
                for (i, f) in inputs.files.iter_mut().enumerate() {
                    task.cancel.check()?;
                    let meta = f.path.metadata().ok();
                    f.modified = meta.as_ref().and_then(|m| m.modified().ok());
                    f.bytes = meta.map_or(0, |m| m.len());
                    if !cache.get(&f.id).is_some_and(|src| {
                        src.error.is_none()
                            && f.modified.is_some()
                            && src.input.modified == f.modified
                            && src.input.bytes == f.bytes
                    }) {
                        missing.push(f.clone());
                        map.push(i);
                    }
                }
                send(Message::Reused(inputs.files.len() - missing.len()));
                let events = send.clone();
                let mut probing = Task::new(move |event| {
                    if let Event::Phase(Some(i), phase) = event {
                        events(Message::Event(Event::Phase(Some(map[i]), phase)))
                    }
                });
                probing.cancel = task.cancel.clone();
                for src in probe_from(&missing, &settings, &probing, 0)? {
                    cache.insert(src.input.id, src);
                }
                let all: Vec<_> = inputs
                    .files
                    .iter()
                    .map(|f| cache.remove(&f.id).unwrap())
                    .collect();
                send(Message::Sources(all.clone()));
                let p = plan(&inputs, &all, &settings, &task)?;
                send(Message::Plan(Box::new(p.clone())));
                if !executing {
                    return Ok(None);
                }
                let p = if retry { p.subset(&selected)? } else { p };
                p.execute(&task).map(Some)
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                .map_err(|_| "Worker panic".to_string())
                .and_then(|r| r.map_err(|e| format!("{e:#}")));
            send(Message::End(result))
        });
    }
    pub fn poll(&mut self) {
        let Some(w) = self.runner.worker.take() else {
            return;
        };
        let idx = |i: usize| w.indices.get(i).copied().unwrap_or(i);
        let mut changed = false;
        for msg in w.rx.try_iter() {
            // Progress-only batches can update totals without revisiting the list.
            changed |= !matches!(msg, Message::Event(Event::Progress(..)));
            match msg {
                Message::Imported(inputs, notices) => {
                    let added = inputs.files.len() - self.inputs.files.len();
                    if !notices.is_empty() {
                        self.notices.push_back((added, notices))
                    }
                    self.inputs = inputs;
                    self.reset()
                }
                Message::Reused(n) => self.report.read = n,
                Message::Sources(s) => {
                    self.doc.inputs.files = s.iter().map(|v| v.input.clone()).collect();
                    self.report.bytes = s.iter().map(|s| s.input.bytes).sum();
                    self.report.duration = s.iter().filter_map(|s| s.info.as_ref()?.seconds).sum();
                    self.sources = s;
                    for row in &mut self.report.rows {
                        row.phase = Phase::Idle
                    }
                }
                Message::Plan(p) => {
                    if w.revision == self.revision {
                        self.plan = Some(p)
                    }
                }
                Message::Event(Event::Phase(i, phase)) => {
                    self.runner.phase = phase;
                    if phase == Phase::Probing {
                        self.report.read += 1
                    }
                    if let Some(i) = i {
                        let n = if matches!(phase, Phase::Probing | Phase::Waiting)
                            && self.plan.is_none()
                        {
                            i
                        } else {
                            idx(i)
                        };
                        if let Some(row) = self.report.rows.get_mut(n) {
                            row.phase = phase
                        }
                    }
                }
                Message::Event(Event::Progress(i, p)) => {
                    let row = &mut self.report.rows[idx(i)];
                    self.report.progress += p - row.progress.replace(p).unwrap_or_default();
                }
                Message::Event(Event::Finished(r)) => {
                    if self.tool().unwrap().map() {
                        let i = idx(r.index);
                        self.report.rows[i].result = Some(r)
                    } else {
                        self.report.message = r.message.clone();
                        self.report.artifact = Some(r)
                    }
                }
                Message::End(result) => {
                    self.runner.phase = Phase::Idle;
                    self.report.elapsed = w.started.elapsed().as_secs();
                    for row in &mut self.report.rows {
                        if row.phase != Phase::Failed {
                            row.phase = Phase::Idle
                        }
                    }
                    match result {
                        Ok(Some(r)) => {
                            self.report.status = Some(
                                if r.status == Status::Success
                                    && self.tool().unwrap().map()
                                    && self.report.rows.iter().any(|r| {
                                        r.result
                                            .as_ref()
                                            .is_none_or(|r| r.status != Status::Success)
                                    })
                                {
                                    Status::Partial
                                } else {
                                    r.status
                                },
                            )
                        }
                        Err(e) => {
                            self.report.message = e;
                            if w.cancel.stopped() {
                                self.report.status = Some(Status::Cancelled)
                            } else if w.executing {
                                self.report.status = Some(Status::Failed)
                            }
                        }
                        _ => {}
                    }
                    self.refresh();
                    if w.cancel.stopped() {
                        self.runner.pending.clear();
                        self.runner.refresh = false
                    }
                    if let Some(paths) = self.runner.pending.pop_front() {
                        self.runner.refresh = false;
                        self.launch(Action::Import(paths))
                    } else if std::mem::take(&mut self.runner.refresh) {
                        self.launch(Action::Update)
                    }
                    return;
                }
            }
        }
        if changed {
            self.refresh()
        }
        self.runner.worker = Some(w)
    }
}
