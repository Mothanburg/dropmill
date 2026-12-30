use anyhow::{Result, ensure};
use dropmill_i18n::tr;
use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Condvar, LazyLock, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub fn check(&self) -> Result<()> {
        ensure!(!self.stopped(), "{}", tr("errors.cancelled"));
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Success,
    Partial,
    Failed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    ProbeFailed,
    Cancelled,
    ProcessingFailed,
    OutputFailed,
}

impl ErrorCode {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::ProbeFailed => "error_code.probe_failed",
            Self::Cancelled => "error_code.cancelled",
            Self::ProcessingFailed => "error_code.processing_failed",
            Self::OutputFailed => "error_code.output_failed",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub index: usize,
    pub status: Status,
    pub output: Option<PathBuf>,
    pub bytes: u64,
    pub message: String,
    pub error_code: Option<ErrorCode>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Phase(Option<usize>, Phase),
    Progress(usize, f64),
    Finished(Outcome),
}

#[derive(Clone)]
pub struct Task {
    pub id: u64,
    pub cancel: Cancel,
    sink: Arc<dyn Fn(Event) + Send + Sync>,
}

impl Task {
    pub fn new(sink: impl Fn(Event) + Send + Sync + 'static) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            cancel: Cancel::default(),
            sink: Arc::new(sink),
        }
    }

    pub fn emit(&self, e: Event) {
        (self.sink)(e);
    }

    pub fn phase(&self, index: Option<usize>, name: Phase) {
        self.emit(Event::Phase(index, name));
    }
}

pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(2, usize::from)
}

pub fn workers() -> usize {
    (cores() / 2).clamp(2, 6)
}

pub fn threads() -> usize {
    (cores() / workers()).clamp(1, 8)
}

pub static CPU: LazyLock<rayon::ThreadPool> = LazyLock::new(|| {
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers())
        .build()
        .unwrap()
});
pub static PROBES: LazyLock<Gate> = LazyLock::new(|| Gate::new(4));
pub static IMAGES: LazyLock<Gate> = LazyLock::new(|| Gate::new(2));
pub static VIDEO: LazyLock<Gate> = LazyLock::new(|| Gate::new(workers()));
pub static HARDWARE: LazyLock<Gate> = LazyLock::new(|| Gate::new(1));

#[derive(Default)]
struct Queue {
    waiting: VecDeque<(u64, u64)>,
    running: HashMap<u64, usize>,
    ticket: u64,
}

pub struct Gate {
    state: Mutex<Queue>,
    changed: Condvar,
    limit: usize,
}

pub struct Permit<'a>(&'a Gate, u64);

impl Gate {
    pub fn new(limit: usize) -> Self {
        Self {
            state: Mutex::default(),
            changed: Condvar::new(),
            limit,
        }
    }

    // Prefer the task with the fewest active slots, then the oldest waiter.
    pub fn acquire(&self, task: &Task, index: Option<usize>) -> Result<Permit<'_>> {
        let mut q = self.state.lock().unwrap();
        q.ticket += 1;
        let id = q.ticket;
        q.waiting.push_back((id, task.id));
        let mut announced = false;
        loop {
            if task.cancel.stopped() {
                q.waiting.retain(|x| x.0 != id);
                self.changed.notify_all();
                task.cancel.check()?;
            }
            if q.running.values().sum::<usize>() < self.limit
                && q.waiting
                    .iter()
                    .min_by_key(|(_, t)| q.running.get(t).copied().unwrap_or_default())
                    .unwrap()
                    .0
                    == id
            {
                q.waiting.retain(|x| x.0 != id);
                *q.running.entry(task.id).or_default() += 1;
                self.changed.notify_all();
                return Ok(Permit(self, task.id));
            }
            if !announced {
                task.phase(index, Phase::Waiting);
                announced = true;
            }
            q = self
                .changed
                .wait_timeout(q, Duration::from_millis(60))
                .unwrap()
                .0;
        }
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        let mut q = self.0.state.lock().unwrap();
        let n = q.running.get_mut(&self.1).unwrap();
        *n -= 1;
        if *n == 0 {
            q.running.remove(&self.1);
        }
        self.0.changed.notify_all();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
    Scanning,
    Probing,
    Checking,
    Waiting,
    Rendering,
    Converting,
    Normalizing,
    Joining,
    Writing,
    Verifying,
    Committing,
    Failed,
}

impl Phase {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Idle => "phase.idle",
            Self::Scanning => "phase.scanning",
            Self::Probing => "phase.probing",
            Self::Checking => "phase.checking",
            Self::Waiting => "phase.waiting",
            Self::Rendering => "phase.rendering",
            Self::Converting => "phase.converting",
            Self::Normalizing => "phase.normalizing",
            Self::Joining => "phase.joining",
            Self::Writing => "phase.writing",
            Self::Verifying => "phase.verifying",
            Self::Committing => "phase.committing",
            Self::Failed => "phase.failed",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key())
    }
}
