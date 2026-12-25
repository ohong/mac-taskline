mod fleet;
mod mac;
mod manage;
mod model;
mod timeline;
mod ui;
use gpui::{prelude::*, *};
use model::*;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    future::poll_fn,
    sync::{Arc, Mutex},
    task::{Poll, Waker},
    time::Duration,
};

static EVENTS: Mutex<(VecDeque<i32>, Option<Waker>)> = Mutex::new((VecDeque::new(), None));
#[unsafe(no_mangle)]
extern "C" fn taskline_open(page: i32) {
    let mut bus = EVENTS.lock().unwrap();
    bus.0.push_back(page);
    if let Some(w) = bus.1.take() {
        drop(bus);
        w.wake();
    }
}
async fn next_event() -> i32 {
    poll_fn(|cx| {
        let mut bus = EVENTS.lock().unwrap();
        if let Some(page) = bus.0.pop_front() {
            Poll::Ready(page)
        } else {
            bus.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    })
    .await
}
// Text for the next FIND event. Links can only open a page or filter the table.
static FIND_TEXT: Mutex<String> = Mutex::new(String::new());
const QUIT: i32 = 11;
const FIND: i32 = 12;
fn page_named(name: &str) -> Option<usize> {
    let name = if name.eq_ignore_ascii_case("ram") {
        "memory"
    } else {
        name
    };
    PAGES.iter().position(|p| p.eq_ignore_ascii_case(name))
}
fn search_text(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect()
}
fn link_text(url: &str) -> Option<String> {
    let mut raw = url
        .strip_prefix("taskline://")?
        .trim_end_matches('/')
        .bytes();
    let mut out = vec![];
    while let Some(b) = raw.next() {
        let hex = |b: Option<u8>| (b? as char).to_digit(16).map(|n| n as u8);
        out.push(if b == b'%' {
            hex(raw.next())? << 4 | hex(raw.next())?
        } else {
            b
        });
    }
    Some(search_text(&String::from_utf8(out).ok()?))
}
#[derive(Clone)]
enum Confirm {
    Signal(Process, bool),
    Change(manage::Item, &'static str),
    Reset,
}
struct Taskline {
    focus: FocusHandle,
    p: Prefs,
    theme: ui::Theme,
    symbols: HashMap<(&'static str, u32), Arc<Image>>,
    page: usize,
    previous: usize,
    paused: bool,
    quick: bool,
    busy: bool,
    pending: bool,
    local: timeline::Readings,
    fleet: fleet::Fleet,
    /// The other Mac on screen, or None for this one.
    machine: Option<String>,
    live: Arc<Snapshot>,
    top_apps: Vec<Id>,
    reveal: Option<Id>,
    rows: Vec<Process>,
    expanded: HashSet<Id>,
    selected: Option<(Id, bool)>,
    query: String,
    selection: (usize, usize),
    searching: bool,
    space: bool,
    scroll: UniformListScrollHandle,
    offset: f32,
    device: usize,
    volumes: bool,
    icons: HashMap<Id, Option<Arc<Image>>>,
    menu: Option<usize>,
    chooser: Option<usize>,
    confirm: Option<Confirm>,
    accept: bool,
    message: String,
    items: Vec<manage::Item>,
    system: bool,
    filtered: bool,
    loading: bool,
    revision: u64,
    drag: Option<(usize, f32, u32, bool)>,
    moved: bool,
}
impl Taskline {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut p = Prefs::parse(&mac::prefs());
        let focus = cx.focus_handle();
        focus.focus(window);
        window.on_window_should_close(cx, |_, cx| {
            cx.hide();
            false
        });
        unsafe { mac::install_menu() }
        let mut message = String::new();
        if p.shortcut && unsafe { mac::hotkey(1) } != 0 {
            p.shortcut = false;
            message = "⌘⇧T is already in use.".into()
        }
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(delay) = this.update(cx, |s, cx| {
                    s.refresh(cx);
                    s.poll(cx);
                    s.p.interval
                }) else {
                    break;
                };
                Timer::after(Duration::from_secs(delay)).await;
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let page = next_event().await;
                if cx
                    .update(|w, cx| {
                        this.update(cx, |s, cx| match page {
                            -3 => {
                                s.quick = false;
                            }
                            -2 => {
                                s.quick = true;
                                s.refresh(cx)
                            }
                            QUIT => cx.quit(),
                            0..=10 | FIND | 20..=22 => {
                                unsafe { mac::show_main_window() };
                                cx.activate(true);
                                w.activate_window();
                                s.focus.focus(w);
                                if page >= 20 && s.confirm.is_none() {
                                    s.reveal = s.top_apps.get(page as usize - 20).copied();
                                    s.watch(None);
                                    s.paused = false;
                                    s.local.timeline.clear_cursor();
                                    s.space = false;
                                    s.p.apps = true;
                                    s.goto(0, cx)
                                } else if page == FIND {
                                    let text = std::mem::take(&mut *FIND_TEXT.lock().unwrap());
                                    s.find(text, cx)
                                } else {
                                    s.goto(page as usize, cx)
                                }
                            }
                            _ => {}
                        })
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let theme = ui::Theme::resolve(p.appearance);
        theme.apply();
        fleet::share(p.share);
        Self {
            focus,
            theme,
            symbols: Default::default(),
            p,
            page: 0,
            previous: 0,
            paused: false,
            quick: false,
            busy: false,
            pending: false,
            local: Default::default(),
            fleet: Default::default(),
            machine: None,
            live: Default::default(),
            top_apps: vec![],
            reveal: None,
            rows: vec![],
            expanded: Default::default(),
            selected: None,
            query: String::new(),
            selection: (0, 0),
            searching: false,
            space: false,
            scroll: Default::default(),
            offset: 0.,
            device: 0,
            volumes: false,
            icons: Default::default(),
            menu: None,
            chooser: None,
            confirm: None,
            accept: false,
            message,
            items: vec![],
            system: false,
            filtered: false,
            loading: false,
            revision: 0,
            drag: None,
            moved: false,
        }
    }
    fn update_meter(&self) {
        let value = match self.p.meter {
            1 => format!("CPU {}", self.live.reading(1)),
            2 => format!("MEM {}", self.live.reading(2)),
            _ => String::new(),
        };
        mac::reading(
            18,
            if self.local.timeline.watching() {
                if value.is_empty() {
                    "● REC".into()
                } else {
                    format!("● REC   {value}")
                }
            } else {
                value
            },
        )
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let visible = unsafe { mac::visible() != 0 };
        if visible && self.update_theme() {
            cx.notify();
        }
        let watching = self.local.timeline.watching();
        if !watching && self.local.timeline.until.take().is_some() {
            self.update_meter();
            cx.notify();
        }
        let active = !self.paused && (visible || watching);
        if !active && !self.quick && self.p.meter == 0 {
            return;
        }
        if self.busy {
            self.pending = true;
            return;
        }
        self.busy = true;
        let page = if visible && active { self.page } else { 1 };
        let quick = self.quick;
        let processes = page == 0 || quick || (active && (matches!(page, 1 | FLEET) || watching));
        let old = self.live.clone();
        let p = self.p.clone();
        let task = cx.background_spawn(async move {
            let stale = old
                .when
                .is_none_or(|t| t.elapsed().as_secs() > p.interval + 1);
            let prime = stale || (processes && old.tasks.is_empty());
            let mut snap = Snapshot::collect(&old, page, &p, processes);
            if prime {
                Timer::after(Duration::from_millis(300)).await;
                snap = Snapshot::collect(&snap, page, &p, processes);
            }
            let apps = if quick {
                let prefs = Prefs {
                    apps: true,
                    mine: p.mine,
                    ..Prefs::default()
                };
                rows(&snap.tasks, &prefs, "", false, &HashSet::new())
                    .into_iter()
                    .filter(|a| a.values[0] >= 0.)
                    .take(3)
                    .collect()
            } else {
                Vec::new()
            };
            (snap, apps)
        });
        cx.spawn(async move |this, cx| {
            let (snap, apps) = task.await;
            let _ = this.update(cx, |s, cx| {
                s.busy = false;
                if quick && s.quick {
                    s.top_apps = apps.iter().map(|a| a.id).collect();
                    mac::reading(
                        19,
                        if apps.is_empty() {
                            "No app readings"
                        } else {
                            "Top apps by CPU"
                        }
                        .into(),
                    );
                    for j in 0..3 {
                        mac::reading(
                            20 + j,
                            apps.get(j)
                                .map(|a| format!("{}     {}", a.name, percent(a.values[0])))
                                .unwrap_or_default(),
                        )
                    }
                }
                for (i, label) in PAGES.iter().enumerate().take(7).skip(1) {
                    mac::reading(
                        i,
                        if i == 6 && snap.devices[i].is_empty() {
                            String::new()
                        } else {
                            format!("{label}     {}", snap.reading(i))
                        },
                    )
                }
                s.live = Arc::new(snap);
                s.update_meter();
                let snap = &s.live;
                if active
                    && !s.paused
                    && (if visible {
                        s.page == page
                    } else {
                        s.local.timeline.watching()
                    })
                {
                    s.local.timeline.record(snap);
                    snap.record(&mut s.local.history);
                    if (1..=6).contains(&page) && s.machine.is_none() {
                        let key = s.local.snap.devices[page].get(s.device).map(|d| &d.key);
                        s.device = snap.devices[page]
                            .iter()
                            .position(|d| Some(&d.key) == key)
                            .unwrap_or(0);
                    }
                    s.local.snap = snap.clone();
                    if page == 0 && s.machine.is_none() {
                        let live: HashSet<_> = s.local.snap.tasks.iter().map(|a| a.id).collect();
                        s.icons.retain(|id, _| live.contains(id));
                        s.expanded.retain(|id| live.contains(id));
                        if let Some(id) = s.reveal.take() {
                            s.expanded.insert(id);
                            s.selected = Some((id, true));
                            s.rebuild();
                            if let Some(index) = s.rows.iter().position(|a| a.id == id) {
                                s.scroll.scroll_to_item(index, ScrollStrategy::Center);
                            } else {
                                s.message = "That app is no longer available.".into()
                            }
                        } else {
                            s.rebuild();
                        }
                    }
                    cx.notify();
                }
                if s.pending {
                    s.pending = false;
                    s.refresh(cx)
                }
            });
        })
        .detach();
    }
    fn rebuild(&mut self) {
        self.rows = rows(
            &self.local.snap.tasks,
            &self.p,
            &self.query,
            self.space,
            &self.expanded,
        );
        if self.current().is_none() {
            self.selected = None;
            self.menu = None;
        }
        if let Some(Confirm::Signal(a, _)) = &self.confirm
            && !self.local.snap.tasks.iter().any(|b| b.id == a.id)
        {
            self.confirm = None;
            self.message = "The process exited or changed.".into();
        }
    }
    fn current(&self) -> Option<&Process> {
        self.rows
            .iter()
            .find(|a| Some((a.id, a.group > 0)) == self.selected)
    }
    fn goto(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.confirm.is_some() {
            return;
        }
        self.drag = None;
        if matches!(i, 7 | 8 | FLEET) {
            self.watch(None)
        }
        if i == FLEET {
            self.paused = false;
            self.local.timeline.clear_cursor()
        }
        if i == 9 && self.page != 9 {
            self.previous = self.page
        }
        self.page = i;
        self.device = 0;
        self.volumes = false;
        self.query.clear();
        self.selection = (0, 0);
        self.searching = false;
        self.menu = None;
        self.chooser = None;
        self.filtered = false;
        self.message.clear();
        self.view_mut().timeline.hover = None;
        self.scroll = Default::default();
        if matches!(i, 7 | 8) {
            self.load(None, cx)
        }
        if i != 0 {
            self.reveal = None
        }
        if i == 0 && !self.replaying() {
            self.rebuild()
        } else {
            self.rows.clear();
            self.selected = None;
        }
        self.refresh(cx);
        self.poll(cx);
        cx.notify();
    }
    /// Processes shows recorded rows, either from the past or from another Mac.
    fn replaying(&self) -> bool {
        self.machine.is_some() || self.view().timeline.cursor.is_some()
    }
    fn find(&mut self, text: String, cx: &mut Context<Self>) {
        if self.confirm.is_some() {
            return;
        }
        self.watch(None);
        if self.view().timeline.cursor.is_some() {
            self.pause(cx)
        }
        self.goto(0, cx);
        self.searching = true;
        self.query = text;
        self.selection = (self.query.len(), self.query.len());
        self.rebuild()
    }
    fn ask(&mut self, confirm: Confirm) {
        self.confirm = Some(confirm);
        self.accept = false
    }
    fn clear_filters(&mut self) {
        self.query.clear();
        self.selection = (0, 0);
        self.filtered = false;
        if self.page == 0 {
            self.space = false;
            self.p.apps = false;
            self.p.mine = false;
            self.save()
        }
    }
    fn toggle_column(&mut self, i: usize) {
        if let Some(j) = self.p.cols.iter().position(|c| *c == i) {
            self.p.cols.remove(j);
            if self.p.sort == i {
                self.p.sort = NAME;
                self.p.desc = false
            }
        } else {
            self.p.cols.insert(0, i)
        }
        self.offset = 0.;
        self.save()
    }
    fn reset_columns(&mut self) {
        let p = Prefs::default();
        self.p.cols = p.cols;
        self.p.widths = p.widths;
        self.p.sort = p.sort;
        self.p.desc = p.desc;
        self.offset = 0.;
        self.save()
    }
    fn choose_column(&mut self, i: usize) {
        if i == NAME {
            self.chooser = None;
            self.reset_columns()
        } else {
            self.chooser = Some(i);
            self.toggle_column(i)
        }
    }
    fn load(&mut self, change: Option<(manage::Item, &'static str)>, cx: &mut Context<Self>) {
        let startup = self.page == 7;
        let system = self.system && !startup;
        self.scroll = Default::default();
        self.loading = true;
        self.items.clear();
        self.message.clear();
        self.revision += 1;
        let revision = self.revision;
        let task = cx.background_spawn(async move {
            let message = change.map(|(item, action)| {
                manage::apply(&item, action)
                    .err()
                    .unwrap_or_else(|| format!("Requested {action} for {}", item.name))
            });
            (manage::list(startup, system), message)
        });
        cx.spawn(async move |this, cx| {
            let (result, message) = task.await;
            let _ = this.update(cx, |s, cx| {
                if s.revision != revision {
                    return;
                }
                s.loading = false;
                if matches!(s.page, 7 | 8) {
                    s.message = message.unwrap_or_default();
                    match result {
                        Ok(list) => s.items = list,
                        Err(e) => s.message = e,
                    }
                    cx.notify()
                }
            });
        })
        .detach();
    }
    fn save(&mut self) {
        fleet::share(self.p.share);
        self.update_theme();
        self.update_meter();
        mac::save(self.p.encode());
        if self.page == 0 && !self.replaying() {
            self.rebuild()
        }
    }
    fn confirm(&mut self, cx: &mut Context<Self>) {
        match self.confirm.take() {
            Some(Confirm::Signal(a, force)) if a.editable() => {
                let err = unsafe { mac::signal_task(a.id.0, a.id.1, force as i32) };
                const EPERM: i32 = 1;
                const ESRCH: i32 = 3;
                self.message = match err {
                    0 => format!("Signal sent to {} ({})", a.name, a.id.0),
                    EPERM => "macOS does not allow this process to be stopped.".into(),
                    ESRCH => "The process exited or changed.".into(),
                    _ => std::io::Error::from_raw_os_error(err).to_string(),
                };
                self.refresh(cx)
            }
            Some(Confirm::Change(item, action)) => self.load(Some((item, action)), cx),
            Some(Confirm::Reset) => {
                unsafe { mac::hotkey(0) };
                self.p = Prefs::default();
                self.offset = 0.;
                self.space = false;
                self.save()
            }
            _ => {}
        }
        cx.notify();
    }
    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        self.menu = None;
        let Some(a) = self.current().cloned() else {
            return;
        };
        match index {
            0 if a.group > 0 => {
                if !self.expanded.remove(&a.id) {
                    self.expanded.insert(a.id);
                }
                self.rebuild()
            }
            0 | 4 => {
                if unsafe { mac::activate_pid(a.id.0) } == 0 {
                    self.message = "No window available for this process.".into()
                }
            }
            1 => {
                cx.write_to_clipboard(ClipboardItem::new_string(a.id.0.to_string()));
                self.message = format!("Copied PID {}", a.id.0)
            }
            2 | 3 if a.editable() => self.ask(Confirm::Signal(a, index == 3)),
            5 => self.goto(9, cx),
            _ => {}
        }
        cx.notify()
    }
    fn pause(&mut self, cx: &mut Context<Self>) {
        self.paused = !self.paused;
        self.local.timeline.until = None;
        self.update_meter();
        if !self.paused {
            self.view_mut().timeline.clear_cursor();
            if self.page == 0 && !self.replaying() {
                self.rebuild()
            }
            self.refresh(cx);
            self.poll(cx)
        }
    }
    fn selected_text(&self) -> std::ops::Range<usize> {
        let (a, b) = self.selection;
        a.min(b)..a.max(b)
    }
    fn edit_search(&mut self, text: &str) {
        let range = self.selected_text();
        let value: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(
                256 - self.query.chars().count().min(256)
                    + self.query[range.clone()].chars().count(),
            )
            .collect();
        let end = range.start + value.len();
        self.query.replace_range(range, &value);
        self.selection = (end, end);
        self.searching = true;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        if self.page == 0 {
            self.selected = None;
            self.rebuild()
        }
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let key = k.key.as_str();
        let m = k.modifiers;
        if m.platform && key == "q" {
            cx.quit();
            return;
        }
        cx.notify();
        if self.confirm.is_some() {
            match key {
                "escape" => self.confirm = None,
                "tab" | "left" | "right" => self.accept = !self.accept,
                "enter" if !e.is_held => {
                    if self.accept {
                        self.confirm(cx)
                    } else {
                        self.confirm = None
                    }
                }
                _ => {}
            }
            return;
        }
        if let Some(i) = self.chooser {
            // NAME stands for the Reset columns row.
            match key {
                "up" => self.chooser = Some((i + NAME) % (NAME + 1)),
                "down" => self.chooser = Some((i + 1) % (NAME + 1)),
                "enter" | "space" => self.choose_column(i),
                _ => self.chooser = None,
            }
            return;
        }
        if self.menu.is_some() {
            let list = self.action_ids();
            let i = list.iter().position(|i| Some(*i) == self.menu).unwrap_or(0);
            match key {
                "up" => self.menu = Some(list[(i + list.len() - 1) % list.len()]),
                "down" => self.menu = Some(list[(i + 1) % list.len()]),
                "enter" => self.choose(list[i], cx),
                _ => self.menu = None,
            }
            return;
        }
        if key == "tab" {
            self.searching = false;
            if m.shift {
                w.focus_prev()
            } else {
                w.focus_next()
            }
            return;
        }
        if !self.focus.is_focused(w) {
            if matches!(key, "enter" | "space") && !m.platform && !m.control {
                return;
            }
            self.focus.focus(w);
            if key == "escape" {
                return;
            }
        }
        if key == "escape" {
            if self.searching || !self.query.is_empty() {
                self.searching = false;
                self.query.clear();
                self.selection = (0, 0);
                if self.page == 0 {
                    self.rebuild()
                }
            } else if self.selected.is_some() {
                self.selected = None
            } else if self.page != 0 || self.machine.is_some() {
                let back = match self.page {
                    9 => self.previous,
                    _ if self.machine.is_some() => FLEET,
                    _ => 0,
                };
                self.goto(back, cx)
            } else {
                cx.hide()
            }
            return;
        }
        if self.searching {
            let (anchor, pos) = self.selection;
            let range = self.selected_text();
            let prev = self.query[..pos]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i);
            let next = pos + self.query[pos..].chars().next().map_or(0, char::len_utf8);
            match key {
                "left" | "right" | "home" | "end" => {
                    let to = match key {
                        "home" => 0,
                        "end" => self.query.len(),
                        "left" if m.platform => 0,
                        "right" if m.platform => self.query.len(),
                        "left" if !m.shift && !range.is_empty() => range.start,
                        "right" if !m.shift && !range.is_empty() => range.end,
                        "left" => prev,
                        _ => next,
                    };
                    self.selection = (if m.shift { anchor } else { to }, to);
                    return;
                }
                "backspace" | "delete" => {
                    if range.is_empty() {
                        self.selection.1 = if key == "delete" {
                            next
                        } else if m.platform {
                            0
                        } else {
                            prev
                        }
                    }
                    self.edit_search("");
                    return;
                }
                "c" | "x" if m.platform => {
                    if !range.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(self.query[range].into()));
                        if key == "x" {
                            self.edit_search("")
                        }
                    }
                    return;
                }
                _ => {}
            }
        }
        if m.platform || m.control {
            match key {
                "w" => cx.hide(),
                "," => self.goto(9, cx),
                "f" => {
                    if !matches!(self.page, 0 | 7 | 8) {
                        self.goto(0, cx)
                    }
                    self.watch(None);
                    if self.page == 0 && self.view().timeline.cursor.is_some() {
                        self.pause(cx)
                    }
                    self.searching = true;
                    self.selection = (0, self.query.len())
                }
                "r" => {
                    if matches!(self.page, 7 | 8) {
                        self.load(None, cx)
                    } else {
                        self.refresh(cx);
                        self.poll(cx)
                    }
                }
                "0" => self.goto(FLEET, cx),
                "v" if self.searching => {
                    if let Some(t) = cx.read_from_clipboard().and_then(|i| i.text()) {
                        self.edit_search(&t)
                    }
                }
                "a" if self.searching => self.selection = (0, self.query.len()),
                _ if ["1", "2", "3", "4", "5", "6", "7", "8", "9"].contains(&key) => {
                    self.goto(key.parse::<usize>().unwrap() - 1, cx)
                }
                _ => {}
            }
            return;
        }
        if (1..=6).contains(&self.page) || (self.page == 0 && self.replaying()) {
            match key {
                "left" | "right" => {
                    if let Some(at) = self.view().timeline.step(key == "right", self.p.span) {
                        self.inspect(at)
                    }
                }
                "space" => self.pause(cx),
                _ => {}
            }
            return;
        }
        if !matches!(self.page, 0 | 7 | 8) {
            return;
        }
        if self.page == 0 {
            let last = self.rows.len().saturating_sub(1);
            let current = self
                .rows
                .iter()
                .position(|a| Some((a.id, a.group > 0)) == self.selected);
            let ix = current.unwrap_or(0);
            let handle = self.scroll.0.borrow().base_handle.clone();
            let line = self.p.appearance.row_height();
            let count = (f32::from(handle.bounds().size.height) / line) as usize;
            let step = count.saturating_sub(1).max(1);
            let dest = match key {
                "up" => Some(ix.saturating_sub(1)),
                "down" => Some(current.map_or(0, |i| i + 1)),
                "pageup" => Some(ix.saturating_sub(step)),
                "pagedown" => Some(ix + step),
                "home" if self.query.is_empty() => Some(0),
                "end" if self.query.is_empty() => Some(last),
                _ => None,
            };
            if let Some(i) = dest
                && let Some(a) = self.rows.get(i.min(last))
            {
                let i = i.min(last);
                self.selected = Some((a.id, a.group > 0));
                self.searching = false;
                let top = (-f32::from(handle.offset().y) / line) as usize;
                if i < top || i >= top + count {
                    self.scroll.scroll_to_item(i, ScrollStrategy::Center)
                }
                return;
            }
            match key {
                "enter" => {
                    if self.current().is_some() && !self.searching {
                        self.choose(0, cx)
                    } else {
                        self.searching = false;
                        self.selected = self.rows.first().map(|a| (a.id, a.group > 0))
                    }
                    return;
                }
                "left" | "right" if self.query.is_empty() => {
                    if let Some(a) = self.current()
                        && a.group > 0
                        && (key == "right") != self.expanded.contains(&a.id)
                    {
                        self.choose(0, cx)
                    }
                    return;
                }
                "delete" | "backspace" if !self.searching && self.selected.is_some() => {
                    self.choose(2, cx);
                    return;
                }
                "menu" | "f10" if self.current().is_some() => {
                    self.menu = Some(0);
                    return;
                }
                _ => {}
            }
        }
        if key == "backspace" {
            self.selection = (
                self.query.char_indices().next_back().map_or(0, |(i, _)| i),
                self.query.len(),
            );
            self.edit_search("")
        } else if let Some(t) = &k.key_char {
            self.edit_search(t)
        }
    }
    fn action_ids(&self) -> Vec<usize> {
        match self.current() {
            Some(a) if a.group > 0 => vec![0, 4, 1, 5],
            Some(a) if a.editable() => vec![0, 1, 5, 2, 3],
            _ => vec![0, 1, 5],
        }
    }
}
actions!(taskline, [Quit, Hide, Settings]);
fn main() {
    let target = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let app = Application::new();
    app.on_open_urls(|urls| {
        let Some(text) = urls.iter().find_map(|url| link_text(url)) else {
            return;
        };
        if let Some(page) = page_named(&text) {
            taskline_open(page as i32)
        } else {
            *FIND_TEXT.lock().unwrap() = text;
            taskline_open(FIND)
        }
    });
    app.on_reopen(|cx| {
        cx.activate(true);
        taskline_open(0)
    });
    app.run(move |cx| {
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-w", Hide, None),
            KeyBinding::new("cmd-,", Settings, None),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &Settings, _| taskline_open(9));
        cx.set_menus(vec![Menu {
            name: "Taskline".into(),
            items: vec![
                MenuItem::action("Settings…", Settings),
                MenuItem::separator(),
                MenuItem::action("Close Window", Hide),
                MenuItem::action("Quit Taskline", Quit),
            ],
        }]);
        let bounds = Bounds::centered(None, size(px(1070.), px(690.)), cx);
        cx.open_window(
            WindowOptions {
                window_background: WindowBackgroundAppearance::Transparent,
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(840.), px(540.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Taskline".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(20.), px(21.))),
                }),
                ..Default::default()
            },
            |w, cx| {
                cx.new(|cx| {
                    let mut app = Taskline::new(w, cx);
                    if let Some(i) = page_named(&target) {
                        app.goto(i, cx)
                    } else {
                        app.query = search_text(&target);
                        app.selection = (app.query.len(), app.query.len());
                    }
                    app
                })
            },
        )
        .unwrap();
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::{link_text, page_named};
    #[test]
    fn links_open_pages_or_filter_processes() {
        let page = |url| page_named(&link_text(url).unwrap());
        assert_eq!(page("taskline://cpu/"), Some(1));
        assert_eq!(page("taskline://RAM"), Some(2));
        let text = link_text("taskline://Google%20Chrome%0A").unwrap();
        assert_eq!(text, "Google Chrome");
        assert_eq!(page_named(&text), None);
        for bad in [
            "https://cpu",
            "taskline://%f",
            "taskline://%zz",
            "taskline://%ff",
        ] {
            assert_eq!(link_text(bad), None);
        }
    }
}
