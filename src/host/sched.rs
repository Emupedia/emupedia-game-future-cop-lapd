//! Who runs next, in the browser: every guest thread is a task, one runs at a time, and a task
//! gives up its turn itself (`host::web::thread`). Plain logic without the browser, so that the
//! tests run it natively. Times are milliseconds on one clock.

use std::collections::VecDeque;

pub type TaskId = u32;
pub type SignalId = u32;

/// What happens next.
#[derive(Debug, PartialEq)]
pub enum Next {
    Run(TaskId),
    /// nothing is ready before this time
    SleepUntil(f64),
    /// nothing is ready and nothing waits for a time
    Idle,
}

struct Waiting {
    task: TaskId,
    /// the signal waited for (None: a sleep)
    on: Option<SignalId>,
    until: Option<f64>,
}

pub struct Scheduler {
    /// in the order they became ready
    ready: VecDeque<TaskId>,
    waiting: Vec<Waiting>,
    /// tasks whose last wait ended at its time, not by its signal
    late: Vec<TaskId>,
    next_id: TaskId,
}

impl Default for Scheduler {
    fn default() -> Scheduler {
        Scheduler::new()
    }
}

impl Scheduler {
    pub const fn new() -> Scheduler {
        Scheduler { ready: VecDeque::new(), waiting: Vec::new(), late: Vec::new(), next_id: 0 }
    }

    /// A new task, ready to run.
    pub fn add(&mut self) -> TaskId {
        let t = self.next_id;
        self.next_id += 1;
        self.ready.push_back(t);
        t
    }

    /// The running task gives up its turn and is ready again, behind the others.
    pub fn yield_now(&mut self, t: TaskId) {
        self.late.retain(|&l| l != t);
        self.ready.push_back(t);
    }

    /// The running task waits until `until`.
    pub fn sleep(&mut self, t: TaskId, until: f64) {
        self.late.retain(|&l| l != t);
        self.waiting.push(Waiting { task: t, on: None, until: Some(until) });
    }

    /// The running task waits for `notify_all(on)`, at the latest until `until`.
    pub fn wait(&mut self, t: TaskId, on: SignalId, until: Option<f64>) {
        self.late.retain(|&l| l != t);
        self.waiting.push(Waiting { task: t, on: Some(on), until });
    }

    pub fn notify_all(&mut self, on: SignalId) {
        let ready = &mut self.ready;
        self.waiting.retain(|w| {
            let woken = w.on == Some(on);
            if woken {
                ready.push_back(w.task);
            }
            !woken
        });
    }

    /// The task is over.
    pub fn finish(&mut self, t: TaskId) {
        self.ready.retain(|&r| r != t);
        self.waiting.retain(|w| w.task != t);
        self.late.retain(|&l| l != t);
    }

    /// The task to run now (it is then running: neither ready nor waiting).
    pub fn next(&mut self, now: f64) -> Next {
        // those whose time has come, the earliest first
        while let Some(k) = self
            .waiting
            .iter()
            .enumerate()
            .filter(|(_, w)| w.until.is_some_and(|u| u <= now))
            .min_by(|(_, a), (_, b)| a.until.partial_cmp(&b.until).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(k, _)| k)
        {
            let w = self.waiting.remove(k);
            if w.on.is_some() {
                self.late.push(w.task);
            }
            self.ready.push_back(w.task);
        }
        if let Some(t) = self.ready.pop_front() {
            return Next::Run(t);
        }
        match self.waiting.iter().filter_map(|w| w.until).min_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)) {
            Some(u) => Next::SleepUntil(u),
            None => Next::Idle,
        }
    }

    /// Whether the task's last wait ended at its time.
    pub fn timed_out(&self, t: TaskId) -> bool {
        self.late.contains(&t)
    }
}
