//! Cooperative controls for read-only scan phases.
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Default)]
pub struct Control(Arc<Progress>);
#[derive(Default)]
struct Progress {
    cancelled: AtomicBool,
    paused: AtomicBool,
    state: Mutex<(usize, String)>,
}

impl Control {
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Relaxed)
    }
    pub fn cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Relaxed)
    }
    pub fn pause(&self, on: bool) {
        self.0.paused.store(on, Ordering::Relaxed)
    }
    pub fn paused(&self) -> bool {
        self.0.paused.load(Ordering::Relaxed)
    }
    pub fn status(&self) -> (usize, String) {
        self.0.state.lock().unwrap().clone()
    }
    pub fn proceed(&self) -> bool {
        while self.paused() && !self.cancelled() {
            std::thread::sleep(Duration::from_millis(60))
        }
        !self.cancelled()
    }
    pub fn visit(&self, p: &Path) -> bool {
        if !self.proceed() {
            return false;
        }
        let mut s = self.0.state.lock().unwrap();
        s.0 += 1;
        s.1 = p.display().to_string();
        true
    }
}
