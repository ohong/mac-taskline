use crate::mac;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    process::Command,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub const FLEET: usize = 10;
pub const PAGES: [&str; 11] = [
    "Processes",
    "CPU",
    "Memory",
    "GPU",
    "Disk",
    "Network",
    "Battery",
    "Startup",
    "Services",
    "Settings",
    "Fleet",
];
pub const FIELDS: [&str; 16] = [
    "CPU",
    "Memory",
    "Space",
    "PID",
    "Disk I/O",
    "Owner",
    "Command line",
    "Parent",
    "Nice",
    "State",
    "Threads",
    "Age",
    "GPU",
    "Download",
    "Upload",
    "Name",
];
pub const NAME: usize = 15;
pub const DEFAULT: &[usize] = &[0, 1, 2, 3, 4];
pub const DASH: &str = "—";
pub fn bytes(mut n: f64) -> String {
    if n < 0. || !n.is_finite() {
        return DASH.into();
    }
    for unit in ["B", "KB", "MB", "GB", "TB", "PB"] {
        // Step up before rounding would print 1024 of the smaller unit.
        if n < 1023.5 || unit == "PB" {
            return if n >= 99.95 || unit == "B" {
                format!("{n:.0} {unit}")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1024.;
    }
    unreachable!()
}
pub fn rate(n: f64) -> String {
    if n < 0. {
        DASH.into()
    } else {
        format!("{}/s", bytes(n))
    }
}
pub fn percent(n: f64) -> String {
    if n < 0. {
        DASH.into()
    } else if n > 0. && n < 0.01 {
        "<0.01%".into()
    } else if n > 0. && n < 0.995 {
        format!("{n:.2}%")
    } else {
        format!("{n:.1}%")
    }
}
// macOS reports whole battery percentages, so a decimal would be invented.
pub fn charge(n: f64) -> String {
    if n < 0. {
        DASH.into()
    } else {
        format!("{n:.0}%")
    }
}
pub fn duration(s: i64) -> String {
    match s {
        86400.. => format!("{}d {}h", s / 86400, s / 3600 % 24),
        3600.. => format!("{}h {}m", s / 3600, s / 60 % 60),
        60.. => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}s", s.max(0)),
    }
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
    Omarchy,
}
impl Appearance {
    pub const ALL: [Self; 4] = [Self::System, Self::Light, Self::Dark, Self::Omarchy];
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::Omarchy => "Omarchy",
        }
    }
    pub fn row_height(self) -> f32 {
        if self == Self::Omarchy { 28. } else { 36. }
    }
}

#[derive(Clone)]
pub struct Prefs {
    pub appearance: Appearance,
    pub cols: Vec<usize>,
    pub widths: [u32; 16],
    pub sort: usize,
    pub desc: bool,
    pub apps: bool,
    pub mine: bool,
    pub icons: bool,
    pub shortcut: bool,
    pub share: bool,
    /// Macs that have answered before, so they stay listed while offline.
    pub fleet: Vec<String>,
    pub meter: usize,
    pub interval: u64,
    pub span: u64,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            cols: DEFAULT.into(),
            widths: [
                86, 105, 96, 78, 110, 110, 360, 78, 72, 95, 92, 96, 82, 115, 115, 230,
            ],
            sort: 0,
            desc: true,
            apps: false,
            mine: false,
            icons: true,
            shortcut: false,
            share: false,
            fleet: vec![],
            meter: 0,
            interval: 2,
            span: 60,
        }
    }
}
impl Prefs {
    pub fn parse(text: &str) -> Self {
        let mut p = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let n = v.parse::<usize>().unwrap_or(usize::MAX);
            match k {
                "appearance" => {
                    p.appearance = Appearance::ALL
                        .into_iter()
                        .find(|a| a.name() == v)
                        .unwrap_or_default()
                }
                "columns" => {
                    p.cols.clear();
                    for i in v.split(',').filter_map(|i| i.parse::<usize>().ok()) {
                        if i < NAME && !p.cols.contains(&i) {
                            p.cols.push(i)
                        }
                    }
                }
                "widths" => {
                    for (w, s) in p.widths.iter_mut().zip(v.split(',')) {
                        if let Ok(n) = s.parse::<u32>() {
                            *w = n.clamp(64, 1600)
                        }
                    }
                }
                "sort" if n <= NAME => p.sort = n,
                "desc" => p.desc = v == "true",
                "mine" => p.mine = v == "true",
                "apps" => p.apps = v == "true",
                "icons" => p.icons = v == "true",
                "shortcut" => p.shortcut = v == "true",
                "share" => p.share = v == "true",
                "fleet" => {
                    p.fleet = v
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .map(Into::into)
                        .collect()
                }
                "meter" if n <= 2 => p.meter = n,
                "interval" if [1, 2, 5].contains(&n) => p.interval = n as u64,
                "span" if [30, 60, 300, 900].contains(&n) => p.span = n as u64,
                _ => {}
            }
        }
        p
    }
    pub fn encode(&self) -> String {
        let cols = self
            .cols
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let widths = self
            .widths
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "columns={cols}\nwidths={widths}\nsort={}\ndesc={}\napps={}\nmine={}\nicons={}\nshortcut={}\ninterval={}\nspan={}\nappearance={}\nmeter={}\nshare={}\nfleet={}",
            self.sort,
            self.desc,
            self.apps,
            self.mine,
            self.icons,
            self.shortcut,
            self.interval,
            self.span,
            self.appearance.name(),
            self.meter,
            self.share,
            self.fleet.join(",")
        )
    }
    pub fn network(&self) -> bool {
        self.cols.contains(&13) || self.cols.contains(&14)
    }
}
pub type Id = (i32, i64);
#[derive(Clone, Default, Debug)]
pub struct Process {
    pub id: Id,
    pub parent: i32,
    pub uid: u32,
    pub name: String,
    pub bundle: String,
    pub owner: String,
    pub title: String,
    pub command: String,
    pub state: String,
    pub app: bool,
    pub here: bool,
    pub values: [f64; 15],
    pub group: usize,
    pub child: bool,
}
impl Process {
    pub fn text(&self, i: usize) -> String {
        if i == NAME {
            return self.name.clone();
        }
        if self.blank(i) {
            return DASH.into();
        }
        let n = self.values[i];
        match i {
            0 | 12 => percent(n),
            1 => bytes(n),
            2 => "Current".into(),
            4 | 13 | 14 => rate(n),
            5 => self.owner.clone(),
            6 => self.command.clone(),
            9 => self.state.clone(),
            11 => duration(n as i64),
            _ => format!("{n:.0}"),
        }
    }
    // A missing reading prints a dash and sorts last in either direction.
    fn blank(&self, i: usize) -> bool {
        (self.group > 0 && matches!(i, 3 | 6..=9))
            || match i {
                NAME | 5 | 8 => false,
                2 => !self.here,
                6 => self.command.is_empty(),
                9 => self.state == DASH,
                10 => self.values[i] <= 0.,
                _ => self.values[i] < 0.,
            }
    }
    pub fn idle(&self, i: usize) -> bool {
        self.blank(i) || (matches!(i, 0 | 1 | 4 | 12..=14) && self.values[i] == 0.)
    }
    fn matches(&self, q: &str) -> bool {
        q.is_empty()
            || self.id.0.to_string().contains(q)
            || [&self.name, &self.title, &self.owner, &self.command]
                .iter()
                .any(|s| s.to_lowercase().contains(q))
    }
    pub fn editable(&self) -> bool {
        self.group == 0
            && self.uid == unsafe { mac::getuid() }
            && self.id.0 > 1
            && self.id.0 != std::process::id() as i32
            && self.state != "Zombie"
            && !matches!(
                self.name.as_str(),
                "launchd"
                    | "loginwindow"
                    | "WindowServer"
                    | "Dock"
                    | "Finder"
                    | "SystemUIServer"
                    | "ControlCenter"
                    | "WindowManager"
                    | "cfprefsd"
                    | "distnoted"
                    | "lsd"
                    | "tccd"
                    | "sharedfilelistd"
                    | "talagentd"
                    | "runningboardd"
                    | "ViewBridgeAuxiliary"
                    | "securityd"
                    | "coreservicesd"
            )
    }
}
pub fn rows(all: &[Process], p: &Prefs, q: &str, space: bool, open: &HashSet<Id>) -> Vec<Process> {
    let q = q.to_lowercase();
    let cmp = |a: &Process, b: &Process| {
        let i = p.sort;
        let (x, y) = (a.blank(i), b.blank(i));
        if x || y {
            return x.cmp(&y).then(a.id.cmp(&b.id));
        }
        let ord = if matches!(i, NAME | 5 | 6 | 9) {
            match i {
                NAME => a.name.cmp(&b.name),
                5 => a.owner.cmp(&b.owner),
                6 => a.command.cmp(&b.command),
                _ => a.state.cmp(&b.state),
            }
        } else {
            a.values[i].total_cmp(&b.values[i])
        };
        let ord = if p.desc { ord.reverse() } else { ord };
        if i == 0 {
            ord.then(b.values[1].total_cmp(&a.values[1]))
        } else {
            ord
        }
        .then(a.id.cmp(&b.id))
    };
    let uid = unsafe { mac::getuid() };
    let mut apps = HashMap::new();
    for a in all.iter().filter(|a| a.app && !a.bundle.is_empty()) {
        let entry = apps.entry((a.uid, &a.bundle)).or_insert(a);
        if (a.here && !entry.here) || (a.here == entry.here && a.id.1 < entry.id.1) {
            *entry = a
        }
    }
    let mut roots = Vec::new();
    let mut children: HashMap<Id, Vec<Process>> = HashMap::new();
    let lookup: HashMap<_, _> = all.iter().map(|a| (a.id.0, a)).collect();
    for a in all {
        if p.mine && a.uid != uid {
            continue;
        }
        let mut root = a;
        if p.apps || space {
            for _ in 0..64 {
                if root.app || root.here || root.parent <= 1 {
                    break;
                }
                let Some(next) = lookup.get(&root.parent) else {
                    break;
                };
                if next.uid != a.uid || next.id.1 > root.id.1 || next.id == root.id {
                    break;
                }
                root = next;
            }
        }
        if space && !root.here {
            continue;
        }
        if p.apps && (root.app || root.here) {
            let leader = apps.get(&(root.uid, &root.bundle)).copied().unwrap_or(root);
            children.entry(leader.id).or_default().push(a.clone())
        } else if !p.apps && a.matches(&q) {
            roots.push(a.clone())
        }
    }
    for (id, items) in &mut children {
        let mut group = lookup[&id.0].clone();
        if !group.matches(&q) && !items.iter().any(|a| a.matches(&q)) {
            continue;
        }
        group.group = items.len();
        for i in [0, 1, 4, 10, 12, 13, 14] {
            group.values[i] = items
                .iter()
                .map(|a| a.values[i])
                .filter(|v| *v >= 0.)
                .reduce(|a, b| a + b)
                .unwrap_or(-1.);
        }
        roots.push(group);
    }
    roots.sort_unstable_by(cmp);
    let mut result = Vec::with_capacity(roots.len());
    for root in roots {
        let id = root.id;
        let expand = root.group > 0 && (open.contains(&id) || (!q.is_empty() && !root.matches(&q)));
        result.push(root);
        if expand && let Some(mut list) = children.remove(&id) {
            list.sort_unstable_by(cmp);
            for mut a in list {
                a.child = true;
                result.push(a)
            }
        }
    }
    result
}

#[derive(Clone)]
pub struct Meter {
    pub label: String,
    pub detail: String,
    pub fraction: f32,
}
impl Meter {
    fn used(label: &str, used: i64, total: i64) -> Self {
        Self {
            label: label.into(),
            detail: format!("{} / {}", bytes(used as f64), bytes(total as f64)),
            fraction: (used as f32 / total as f32).clamp(0., 1.),
        }
    }
}
#[derive(Default, Clone)]
pub struct Device {
    pub key: String,
    pub name: String,
    pub primary: f64,
    pub secondary: f64,
    pub details: Vec<(String, String)>,
    pub meters: Vec<Meter>,
}
impl Device {
    fn new(key: &str, name: &str, primary: f64) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            primary,
            secondary: -1.,
            details: vec![],
            meters: vec![],
        }
    }
    fn add(&mut self, label: &str, value: String) {
        self.details.push((label.into(), value))
    }
}
#[derive(Default)]
pub struct Snapshot {
    pub devices: [Vec<Device>; 7],
    pub tasks: Vec<Process>,
    pub physical_memory: u64,
    pub cores: Vec<f64>,
    pub volumes: Vec<Meter>,
    pub when: Option<Instant>,
    sample_ns: Option<u64>,
    counters: HashMap<String, Vec<i64>>,
    proc_counters: HashMap<Id, [i64; 5]>,
}
pub type History = HashMap<String, VecDeque<(Instant, f64, f64)>>;
fn delta(a: i64, b: i64) -> f64 {
    if b < 0 || a < b { -1. } else { (a - b) as f64 }
}
fn number(s: &str) -> i64 {
    s.parse().unwrap_or(-1)
}
fn nettop() -> HashMap<i32, (i64, i64)> {
    let mut data = HashMap::new();
    if let Ok(out) = Command::new("/usr/bin/nettop")
        .args(["-n", "-P", "-L", "1", "-x", "-J", "bytes_in,bytes_out"])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let mut parts = line.trim_end_matches(',').rsplitn(3, ',');
            if let (Some(tx), Some(rx), Some(name)) = (parts.next(), parts.next(), parts.next())
                && let Some((_, pid)) = name.rsplit_once('.')
                && let Ok(pid) = pid.parse()
            {
                data.insert(pid, (number(rx), number(tx)));
            }
        }
    }
    data
}
impl Snapshot {
    #[cfg(test)]
    pub fn sample(old: &Self, page: usize, p: &Prefs) -> Self {
        Self::collect(old, page, p, page == 0)
    }
    pub fn collect(old: &Self, page: usize, p: &Prefs, processes: bool) -> Self {
        let commands = page == 0 && p.cols.contains(&6);
        let gpu = page == 0 && p.cols.contains(&12);
        let volumes = page == 4;
        let (raw, net) = if page == 0 && p.network() {
            std::thread::scope(|scope| {
                let net_handle = scope.spawn(nettop);
                let raw = mac::sample(processes, commands, gpu, volumes);
                let net = net_handle.join().unwrap_or_default();
                (raw, net)
            })
        } else {
            (
                mac::sample(processes, commands, gpu, volumes),
                HashMap::new(),
            )
        };
        Self::parse(&raw, old, net)
    }
    fn parse(raw: &str, old: &Self, net: HashMap<i32, (i64, i64)>) -> Self {
        let mut s = Self::default();
        let at = Instant::now();
        s.when = Some(at);
        let mut elapsed = old
            .when
            .map(|t| at.duration_since(t).as_secs_f64())
            .unwrap_or(1.)
            .max(0.001);
        let mut gpu: HashMap<i32, i64> = HashMap::new();
        let mut busy = 0.;
        let mut user_busy = 0.;
        let mut sys_busy = 0.;
        let mut has_split = false;
        let mut total = 0.;
        let time = now();
        for line in raw.lines() {
            let f: Vec<_> = line.split('\t').collect();
            let n = |i: usize| f.get(i).map_or(-1, |s| number(s));
            let mut change = |key: String, vals: Vec<i64>| {
                let prior = old.counters.get(&key);
                let diff = vals
                    .iter()
                    .enumerate()
                    .map(|(i, v)| delta(*v, prior.and_then(|r| r.get(i)).copied().unwrap_or(-1)))
                    .collect::<Vec<_>>();
                s.counters.insert(key, vals);
                diff
            };
            match f[0] {
                "t" => {
                    if let Some(ns) = f.get(1).and_then(|v| v.parse::<u64>().ok()) {
                        s.sample_ns = Some(ns);
                        if let Some(prev_ns) = old.sample_ns
                            && ns > prev_ns
                        {
                            elapsed = ((ns - prev_ns) as f64 / 1e9).max(0.001);
                        }
                    }
                }
                "c" => {
                    let vals = if f.len() >= 5 {
                        vec![n(1), n(2), n(3), n(4)]
                    } else {
                        vec![n(1), n(2)]
                    };
                    let v = change(format!("c{}", s.cores.len()), vals);
                    let sum = v[0] + v[1];
                    s.cores.push(if v[0] >= 0. && v[1] >= 0. && sum > 0. {
                        busy += v[0];
                        total += sum;
                        if v.len() >= 4 && v[2] >= 0. && v[3] >= 0. {
                            user_busy += v[2];
                            sys_busy += v[3];
                            has_split = true;
                        }
                        100. * v[0] / sum
                    } else {
                        -1.
                    });
                }
                "m" => {
                    let mut cpu = Device::new(
                        "cpu",
                        f[8],
                        if total > 0. { 100. * busy / total } else { -1. },
                    );
                    if has_split && total > 0. {
                        cpu.add("User", percent(100. * user_busy / total));
                        cpu.add("System", percent(100. * sys_busy / total));
                    }
                    cpu.add("Logical processors", s.cores.len().to_string());
                    cpu.add("Load · 1 / 5 / 15 min", f[9..12].join("   "));
                    cpu.add("Uptime", duration(n(12)));
                    if n(13) > 0 {
                        cpu.add(
                            "Reported frequency",
                            format!("{:.2} GHz", n(13) as f64 / 1e9),
                        )
                    }
                    if n(14) > 0 && n(15) > 0 {
                        cpu.add("Core clusters", format!("{} + {}", n(14), n(15)))
                    }
                    s.devices[1].push(cpu);
                    let phys = n(1).max(0);
                    s.physical_memory = phys as u64;
                    let (used, app_mem, cached_files, pressure) = if f.len() >= 18 {
                        let app = n(16).max(0);
                        let cached = n(17).max(0);
                        let wired = n(4).max(0);
                        let compressed = n(5).max(0);
                        let used = (app + wired + compressed).clamp(0, phys);
                        (used, Some(app), Some(cached), f.get(18).map(|s| number(s)))
                    } else {
                        ((phys - n(2) - n(3)).max(0), None, None, None)
                    };
                    let pct = if phys > 0 {
                        100. * used as f64 / phys as f64
                    } else {
                        -1.
                    };
                    let mut ram = Device::new("ram", "Physical memory", pct);
                    ram.add("In use", bytes(used as f64));
                    ram.add("Installed", bytes(phys as f64));
                    if let (Some(app), Some(cached)) = (app_mem, cached_files) {
                        ram.add("App memory", bytes(app as f64));
                        ram.add("Cached files", bytes(cached as f64));
                    } else {
                        ram.add("Free", bytes(n(2) as f64));
                        ram.add("Inactive", bytes(n(3) as f64));
                    }
                    ram.add("Wired", bytes(n(4) as f64));
                    ram.add("Compressed", bytes(n(5) as f64));
                    if let Some(level) = pressure
                        && level >= 0
                    {
                        let label = match level {
                            1 => "Normal",
                            2 => "Warning",
                            4 => "Critical",
                            _ => DASH,
                        };
                        ram.add("Pressure", label.into());
                        ram.add("Free", bytes(n(2) as f64));
                    }
                    ram.add("Swap used", bytes(n(6) as f64));
                    ram.add("Swap total", bytes(n(7) as f64));
                    ram.add("Available", bytes((phys - used) as f64));
                    ram.meters.push(Meter::used("Memory", used, n(1)));
                    if n(7) > 0 {
                        ram.meters.push(Meter::used("Swap", n(6), n(7)))
                    }
                    s.devices[2].push(ram);
                }
                "x" => {
                    if n(1) > 0 {
                        s.devices[1][0].add("Physical cores", f[1].into())
                    }
                }
                "s" => {
                    let key = format!("d{}", f[1]);
                    if n(2) > 0
                        && let Some(d) = s.devices[4].iter_mut().find(|d| d.key == key)
                    {
                        d.add("Capacity", bytes(n(2) as f64))
                    }
                }
                "d" | "n" => {
                    let disk = f[0] == "d";
                    let key = format!("{}{}", f[0], f[1]);
                    let i = if disk { 3 } else { 2 };
                    let diff = change(key.clone(), f[i..].iter().map(|v| number(v)).collect());
                    let mut d =
                        Device::new(&key, if disk { f[2] } else { f[1] }, diff[0] / elapsed);
                    d.secondary = diff[1] / elapsed;
                    if !disk && f.get(4) == Some(&"0") {
                        d.name.push_str(" (down)");
                        d.primary = -1.;
                        d.secondary = -1.;
                        d.add("Status", "Interface down".into());
                        s.devices[5].push(d);
                        continue;
                    }
                    for (j, change) in diff.iter().enumerate().take(2) {
                        let label = if disk {
                            ["Read", "Write"]
                        } else {
                            ["Download", "Upload"]
                        }[j];
                        d.add(label, rate(*change / elapsed));
                        d.add(&format!("{label} total"), bytes(n(i + j) as f64));
                    }
                    if disk {
                        d.add(
                            "IOPS",
                            if diff[2] >= 0. {
                                format!("{:.1}", diff[2] / elapsed)
                            } else {
                                DASH.into()
                            },
                        );
                        d.add(
                            "Mean service time",
                            if diff[2] > 0. && diff[3] >= 0. {
                                format!("{:.2} ms", diff[3] / diff[2] / 1e6)
                            } else {
                                DASH.into()
                            },
                        );
                    }
                    s.devices[if disk { 4 } else { 5 }].push(d);
                }
                "g" => {
                    let mut d = Device::new(&format!("g{}", f[1]), f[2], n(3) as f64);
                    d.add("Renderer", percent(n(4) as f64));
                    d.add("Tiler", percent(n(5) as f64));
                    d.add("Memory in use", bytes(n(6) as f64));
                    d.add("Allocated", bytes(n(7) as f64));
                    for (j, label) in [(8, "VRAM used"), (9, "VRAM total")] {
                        if n(j) >= 0 {
                            d.add(label, bytes(n(j) as f64))
                        }
                    }
                    if n(8) >= 0 && n(9) > 0 {
                        d.meters.push(Meter::used("VRAM", n(8), n(9)))
                    }
                    if n(10) > 0 {
                        d.add("Temperature", format!("{} °C", n(10)))
                    }
                    if n(11) > 0 {
                        d.add("Core clock", format!("{} MHz", n(11)))
                    }
                    if n(12) > 0 {
                        d.add("Fan speed", format!("{} RPM", n(12)))
                    }
                    s.devices[3].push(d)
                }
                "b" => {
                    let mut d = Device::new("battery", "Internal battery", n(1) as f64);
                    d.add(
                        "Source",
                        if n(4) == 1 {
                            "Charging"
                        } else if n(3) == 1 {
                            "Power adapter"
                        } else {
                            "Battery"
                        }
                        .into(),
                    );
                    d.add("Cycles", f[2].into());
                    d.add(
                        "Health",
                        if n(9) > 0 {
                            percent(100. * n(8) as f64 / n(9) as f64)
                        } else {
                            DASH.into()
                        },
                    );
                    for (j, label) in [(8, "Full capacity"), (9, "Design capacity")] {
                        if n(j) > 0 {
                            d.add(label, format!("{} mAh", n(j)))
                        }
                    }
                    d.meters.push(Meter {
                        label: "Charge".into(),
                        detail: charge(d.primary),
                        fraction: (d.primary as f32 / 100.).clamp(0., 1.),
                    });
                    d.add(
                        "Power",
                        format!("{:.2} W", (n(5) * n(6)).abs() as f64 / 1e6),
                    );
                    d.add("Voltage", format!("{:.2} V", n(6) as f64 / 1000.));
                    d.add(
                        "Time remaining",
                        if (1..65535).contains(&n(7)) {
                            duration(60 * n(7))
                        } else {
                            DASH.into()
                        },
                    );
                    s.devices[6].push(d);
                }
                "v" => s.volumes.push(Meter {
                    label: format!("{}  ·  {}", f[1], f[2]),
                    detail: format!("{} available of {}", bytes(n(4) as f64), bytes(n(3) as f64)),
                    fraction: (1. - n(4) as f32 / n(3) as f32).clamp(0., 1.),
                }),
                "a" => *gpu.entry(n(1) as i32).or_default() += n(2),
                "p" => {
                    let id = (n(1) as i32, n(4));
                    let (rx, tx) = net.get(&id.0).copied().unwrap_or((-1, -1));
                    let vals = [n(7), n(9), gpu.get(&id.0).copied().unwrap_or(-1), rx, tx];
                    let prev = old.proc_counters.get(&id).copied().unwrap_or([-1; 5]);
                    let speed = |i: usize| {
                        let diff = delta(vals[i], prev[i]);
                        if diff < 0. { -1. } else { diff / elapsed }
                    };
                    let util = |i, cores: f64| {
                        let v = speed(i);
                        if v < 0. {
                            -1.
                        } else {
                            (v / 1e7 / cores).min(100.)
                        }
                    };
                    s.proc_counters.insert(id, vals);
                    let state = match n(12) {
                        1 => "Starting",
                        2 => "Running",
                        3 => "Sleeping",
                        4 => "Stopped",
                        5 => "Zombie",
                        _ => DASH,
                    };
                    s.tasks.push(Process {
                        id,
                        parent: n(2) as i32,
                        uid: n(3) as u32,
                        name: f[5].into(),
                        owner: f[6].into(),
                        title: f[15].into(),
                        command: f[16].into(),
                        bundle: f[17].into(),
                        state: state.into(),
                        app: n(13) == 1,
                        here: n(14) == 1,
                        values: [
                            util(0, s.cores.len().max(1) as f64),
                            n(8) as f64,
                            n(14) as f64,
                            n(1) as f64,
                            speed(1),
                            0.,
                            0.,
                            n(2) as f64,
                            n(11) as f64,
                            0.,
                            n(10) as f64,
                            (time - id.1 / 1000000) as f64,
                            util(2, 1.),
                            speed(3),
                            speed(4),
                        ],
                        ..Default::default()
                    });
                }
                _ => {}
            }
        }
        for i in [4, 5] {
            let list = &mut s.devices[i];
            if list.len() > 1 {
                list.sort_by_key(|d| d.name.clone());
                let mut all = Device::new(
                    if i == 4 { "disk" } else { "net" },
                    if i == 4 { "All drives" } else { "All adapters" },
                    -1.,
                );
                for d in list.iter() {
                    if d.primary >= 0. {
                        all.primary = all.primary.max(0.) + d.primary
                    }
                    if d.secondary >= 0. {
                        all.secondary = all.secondary.max(0.) + d.secondary
                    }
                    all.add(
                        &d.name,
                        format!("{}   /   {}", rate(d.primary), rate(d.secondary)),
                    );
                }
                list.insert(0, all);
            }
        }
        s
    }
    pub fn record(&self, history: &mut History) {
        let Some(t) = self.when else { return };
        history.retain(|_, v| {
            while v
                .front()
                .is_some_and(|a| t.duration_since(a.0).as_secs() > 900)
            {
                v.pop_front();
            }
            !v.is_empty()
        });
        for d in self.devices.iter().flatten() {
            history
                .entry(d.key.clone())
                .or_default()
                .push_back((t, d.primary, d.secondary));
        }
    }
    pub fn reading(&self, i: usize) -> String {
        let Some(d) = self.devices[i].first() else {
            return DASH.into();
        };
        Self::format_reading(i, d.primary, d.secondary)
    }
    pub fn format_reading(i: usize, a: f64, b: f64) -> String {
        if matches!(i, 4 | 5) {
            if a < 0. || b < 0. {
                DASH.into()
            } else {
                rate(a + b)
            }
        } else if i == 6 {
            charge(a)
        } else {
            percent(a)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appearance_survives_relaunch_and_old_layouts_follow_macos() {
        for appearance in Appearance::ALL {
            let prefs = Prefs {
                appearance,
                ..Prefs::default()
            };
            assert_eq!(Prefs::parse(&prefs.encode()).appearance, appearance);
        }
        for legacy in ["apps=true", "appearance=unknown"] {
            assert_eq!(Prefs::parse(legacy).appearance, Appearance::System);
        }
    }
    #[test]
    fn user_settings_round_trip_and_reject_invalid_columns() {
        let p = Prefs::parse(
            "columns=0,1,1,16,15,6,4\nsort=15\nwidths=4,80000\ninterval=0\nspan=300\napps=true\nmeter=2\nshare=true\nfleet=mini,mallory",
        );
        assert_eq!(p.cols, [0, 1, 6, 4]);
        assert_eq!(p.interval, 2);
        assert_eq!(p.meter, 2);
        assert!(p.share && !Prefs::default().share);
        assert_eq!(p.fleet, ["mini", "mallory"]);
        assert_eq!(p.widths[..2], [64, 1600]);
        assert_eq!(p.encode(), Prefs::parse(&p.encode()).encode())
    }
    #[test]
    fn small_readings_and_unit_boundaries_stay_legible() {
        assert_eq!(
            [0., 0.004, 0.5, 0.996, 12.34, -1.].map(percent),
            ["0.0%", "<0.01%", "0.50%", "1.0%", "12.3%", DASH]
        );
        assert_eq!(bytes(1023.7 * 1024.), "1.0 MB");
        assert_eq!(bytes(99.96 * 1024.), "100 KB");
    }
    #[test]
    fn missing_values_sort_last_and_groups_total_threads() {
        let task = |pid, cpu, threads| {
            let mut a = Process {
                id: (pid, pid as i64),
                app: true,
                ..Process::default()
            };
            a.values[0] = cpu;
            a.values[10] = threads;
            a
        };
        let mut worker = task(4, 1., 5.);
        worker.app = false;
        worker.parent = 2;
        let all = [task(1, -1., 1.), task(2, 3., 2.), task(3, 9., 1.), worker];
        for (desc, order) in [(true, [3, 2, 4, 1]), (false, [4, 2, 3, 1])] {
            let p = Prefs {
                desc,
                ..Prefs::default()
            };
            let ids: Vec<_> = rows(&all, &p, "", false, &HashSet::new())
                .iter()
                .map(|a| a.id.0)
                .collect();
            assert_eq!(ids, order);
        }
        let p = Prefs {
            apps: true,
            ..Prefs::default()
        };
        let groups = rows(&all, &p, "", false, &HashSet::new());
        let group = groups.iter().find(|a| a.id.0 == 2).unwrap();
        assert_eq!((group.text(10), group.text(3)), ("7".into(), DASH.into()));
    }
    #[test]
    fn group_search_handles_descendants_and_reused_pids() {
        let app = Process {
            id: (11, 100),
            name: "Browser".into(),
            app: true,
            here: true,
            ..Process::default()
        };
        let child = Process {
            id: (12, 101),
            name: "Worker".into(),
            parent: 11,
            ..Process::default()
        };
        let mut stale = child.clone();
        stale.id = (13, 99);
        let mut foreign = child.clone();
        foreign.uid = 1;
        foreign.id = (14, 102);
        let all = [app, child, stale, foreign];
        let p = Prefs {
            apps: true,
            ..Prefs::default()
        };
        let r = rows(&all, &p, "worker", true, &HashSet::new());
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].group, 2);
        assert!(!r[0].editable());
        assert!(r[1].child && r[2].child);
        assert_eq!(rows(&all, &p, "browser", false, &HashSet::new()).len(), 1)
    }
    #[test]
    fn live_sampling_and_identity_checked_signals() {
        use std::os::unix::process::ExitStatusExt;
        for force in [false, true] {
            let mut process = Command::new("/bin/sleep").arg("12").spawn().unwrap();
            let pid = process.id() as i32;
            let mut p = Prefs::default();
            p.cols.extend([6, 12, 13, 14]);
            let a = Snapshot::sample(&Snapshot::default(), 0, &p);
            let b = Snapshot::sample(&a, 0, &p);
            assert!(!b.cores.is_empty());
            assert!(b.devices[1][0].primary >= 0.);
            assert!(b.devices[2][0].primary > 0.);
            for (page, label) in [(1, "Physical cores"), (2, "Cached files"), (4, "Capacity")] {
                assert!(
                    b.devices[page]
                        .iter()
                        .flat_map(|d| &d.details)
                        .any(|(k, v)| k == label && v != DASH && v != "0 B"),
                    "missing {label}"
                );
            }
            let child = b.tasks.iter().find(|t| t.id.0 == pid).unwrap();
            assert!(child.editable());
            assert!(child.command.contains("sleep"));
            assert_ne!(
                unsafe { mac::signal_task(pid, child.id.1 + 1, force as i32) },
                0
            );
            assert!(process.try_wait().unwrap().is_none());
            assert_eq!(
                unsafe { mac::signal_task(pid, child.id.1, force as i32) },
                0
            );
            assert_eq!(
                process.wait().unwrap().signal(),
                Some(if force { 9 } else { 15 })
            );
        }
    }
    #[test]
    fn sampler_measurement_accuracy_and_backwards_compat() {
        let first = concat!(
            "t\t1000000000\n",
            "c\t100\t300\t70\t30\n",
            "c\t200\t200\t150\t50\n",
            "m\t1000\t100\t200\t200\t150\t0\t0\tApple M5\t1.00\t1.00\t1.00\t60\t0\t4\t4\t400\t150\t1\n",
            "p\t42\t1\t501\t1000\tworker\tuser\t1000000000\t524288\t1000\t4\t0\t3\t0\t0\t\tworker --fast\t\n",
        );
        let second = concat!(
            "t\t3000000000\n",
            "c\t150\t450\t105\t45\n",
            "c\t250\t350\t185\t65\n",
            "m\t1000\t100\t200\t200\t150\t0\t0\tApple M5\t1.00\t1.00\t1.00\t62\t0\t4\t4\t400\t150\t2\n",
            "p\t42\t1\t501\t1000\tworker\tuser\t2000000000\t524288\t5000\t4\t0\t2\t0\t0\t\tworker --fast\t\n",
        );
        let a = Snapshot::parse(first, &Snapshot::default(), HashMap::new());
        let b = Snapshot::parse(second, &a, HashMap::new());
        // Elapsed comes from monotonic kernel timestamp (2.0s), not Instant::now() (~0ms).
        // Core 0: busy delta=50, idle delta=150 -> 25%; Core 1: busy=50, idle=150 -> 25%.
        assert!((b.cores[0] - 25.0).abs() < 1e-6);
        assert!((b.devices[1][0].primary - 25.0).abs() < 1e-6);
        // User delta = 35 + 35 = 70 / 400 = 17.5%; System delta = 15 + 15 = 30 / 400 = 7.5%.
        assert!(
            b.devices[1][0]
                .details
                .iter()
                .any(|(k, v)| k == "User" && v == "17.5%")
        );
        assert!(
            b.devices[1][0]
                .details
                .iter()
                .any(|(k, v)| k == "System" && v == "7.5%")
        );
        // Activity Monitor memory used = app(400) + wired(200) + compressed(150) = 750 / 1000 = 75%.
        assert!((b.devices[2][0].primary - 75.0).abs() < 1e-6);
        assert!(
            b.devices[2][0]
                .details
                .iter()
                .any(|(k, v)| k == "Pressure" && v == "Warning")
        );
        // Process 42: CPU delta = 1s over 2s elapsed across 2 cores = 25%; Disk = 4000B / 2s = 2000 B/s.
        let proc42 = &b.tasks[0];
        assert!((proc42.values[0] - 25.0).abs() < 1e-6);
        assert!((proc42.values[4] - 2000.0).abs() < 1e-6);
        assert_eq!(proc42.state, "Running");
        assert_eq!(a.tasks[0].state, "Sleeping");

        // Legacy 16-field `m` and 3-field `c` lines still parse cleanly.
        let legacy =
            "c\t10\t90\nm\t1000\t100\t200\t200\t150\t0\t0\tIntel\t0.10\t0.10\t0.10\t10\t0\t0\t0\n";
        let s = Snapshot::parse(legacy, &Snapshot::default(), HashMap::new());
        assert!((s.devices[2][0].primary - 70.0).abs() < 1e-6);
    }
    #[test]
    fn read_only_management() {
        for (startup, system) in [(true, false), (false, false), (false, true)] {
            let items = crate::manage::list(startup, system).unwrap();
            if !startup {
                assert!(!items.is_empty())
            }
            if system {
                assert!(items.iter().all(|a| a.actions(false).is_empty()))
            }
        }
    }
}
