use super::{History, Id, Process, Snapshot, Taskline, mac};
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

/// Everything the performance pages draw for one Mac.
#[derive(Default)]
pub struct Readings {
    pub snap: Arc<Snapshot>,
    pub history: History,
    pub timeline: Timeline,
}

#[derive(Default)]
pub struct Timeline {
    pub frames: VecDeque<Frame>,
    pub cursor: Option<Instant>,
    pub hover: Option<Instant>,
    pub until: Option<Instant>,
}
pub struct Frame {
    pub at: Instant,
    pub clock: String,
    pub top: Vec<(Id, String, f64)>,
}
pub fn busiest(snap: &Snapshot) -> Vec<(Id, String, f64)> {
    let mut tasks: Vec<_> = snap.tasks.iter().filter(|p| p.values[0] >= 0.).collect();
    let cmp =
        |a: &&Process, b: &&Process| b.values[0].total_cmp(&a.values[0]).then(a.id.cmp(&b.id));
    if tasks.len() > 5 {
        tasks.select_nth_unstable_by(5, cmp);
        tasks.truncate(5)
    }
    tasks.sort_unstable_by(cmp);
    tasks
        .into_iter()
        .map(|p| (p.id, p.name.clone(), p.values[0]))
        .collect()
}
impl Timeline {
    pub fn watching(&self) -> bool {
        self.until.is_some_and(|end| end > Instant::now())
    }
    pub fn clear_cursor(&mut self) {
        self.cursor = None;
        self.hover = None;
    }
    pub fn record(&mut self, snap: &Snapshot) {
        let Some(at) = snap.when else { return };
        while self
            .frames
            .front()
            .is_some_and(|f| at.duration_since(f.at).as_secs() > 900)
            || self.frames.len() >= 1800
        {
            self.frames.pop_front();
        }
        self.frames.push_back(Frame {
            at,
            clock: mac::clock(),
            top: busiest(snap),
        })
    }
    pub fn step(&self, right: bool, span: u64) -> Option<Instant> {
        let end = self.frames.back()?.at;
        let cur = self.cursor.or(self.hover).unwrap_or(end);
        let dst = if right {
            self.frames.iter().find(|f| f.at > cur)
        } else {
            self.frames
                .iter()
                .rev()
                .find(|f| f.at < cur && end.duration_since(f.at) <= Duration::from_secs(span))
        };
        Some(dst.map_or(cur, |f| f.at))
    }
}
impl Taskline {
    pub fn inspect(&mut self, at: Instant) {
        self.local.timeline.until = None;
        let timeline = &mut self.view_mut().timeline;
        timeline.cursor = Some(at);
        timeline.hover = None;
        self.paused = true;
        self.update_meter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_keeps_exited_processes_and_marks_missing_samples() {
        let mut history = Timeline::default();
        let mut snap = Snapshot::default();
        let start = Instant::now();
        snap.when = Some(start);
        for pid in 1..=8 {
            let mut p = Process {
                id: (pid, 1),
                name: format!("build-{pid}"),
                ..Default::default()
            };
            p.values[0] = pid as f64;
            snap.tasks.push(p);
        }
        history.record(&snap);
        snap.tasks.clear();
        snap.when = Some(start + Duration::from_secs(2));
        history.record(&snap);
        assert!(history.frames.back().unwrap().top.is_empty());
        assert_eq!(history.step(false, 60), Some(start));
        let old = &history.frames.front().unwrap().top;
        assert_eq!(old.len(), 5);
        assert_eq!(old[0], ((8, 1), "build-8".into(), 8.));
        snap.when = Some(start + Duration::from_secs(901));
        history.record(&snap);
        assert_eq!(history.frames.len(), 2);
        assert_eq!(history.step(false, 60), snap.when);
    }
}
