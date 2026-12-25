//! Each sharing Mac answers one-line requests on its Tailscale address. Tailscale
//! encrypts the connection and vouches for the source address, so an address owned
//! by the same Tailscale user is the whole access check.
use super::{
    Taskline, mac,
    model::*,
    timeline::{self, Frame, Readings},
};
use gpui::{AppContext, Context};
use std::{
    collections::VecDeque,
    fmt::Write as _,
    io::{self, Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
    os::fd::AsRawFd,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

const PORT: u16 = 8275;
const PROTOCOL: &str = "taskline 1";
pub const STEP: Duration = Duration::from_secs(2);
const KEEP: Duration = Duration::from_secs(900);
const RECHECK: Duration = Duration::from_secs(30);
const MAX_REPLY: u64 = 8 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Peer {
    pub name: String,
    pub ips: Vec<IpAddr>,
    pub mac: bool,
    pub online: bool,
}
/// This Mac first, then every other untagged device owned by the same user.
fn tailnet() -> Result<(Peer, Vec<Peer>), String> {
    const PATHS: [&str; 3] = [
        "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        "/opt/homebrew/bin/tailscale",
        "/usr/local/bin/tailscale",
    ];
    let path = PATHS
        .into_iter()
        .find(|p| std::path::Path::new(p).exists())
        .ok_or("Install Tailscale to connect your Macs.")?;
    let mut child = Command::new(path)
        .args(["status", "--json"])
        // Without this, the app's binary starts its interface and never exits.
        .env("TAILSCALE_BE_CLI", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Tailscale could not start: {e}"))?;
    let mut out = child.stdout.take().unwrap();
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut json = Vec::new();
        let _ = out.read_to_end(&mut json);
        let _ = send.send(json);
    });
    let json = receive.recv_timeout(Duration::from_secs(5));
    if json.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    let json = json.map_err(|_| "Tailscale did not respond.")?;
    parse_peers(&mac::tailnet(&json)).ok_or("Tailscale is not connected.".into())
}
fn parse_peers(text: &str) -> Option<(Peer, Vec<Peer>)> {
    let mut peers = text.lines().filter_map(|line| {
        let f: Vec<_> = line.split('\t').collect();
        let [name, ips, os, online] = f[..] else {
            return None;
        };
        Some(Peer {
            name: name.into(),
            ips: ips.split(',').filter_map(|ip| ip.parse().ok()).collect(),
            mac: os == "macOS",
            online: online == "1",
        })
    });
    let me = peers.next().filter(|p| !p.ips.is_empty())?;
    Some((me, peers.filter(|p| !p.ips.is_empty()).collect()))
}

struct Sample {
    seq: u64,
    // Wall time keeps counting through sleep, unlike Instant.
    at: SystemTime,
    clock: String,
    top: Vec<(Id, String, f64)>,
    values: Vec<(String, f64, f64)>,
}
struct Recorder {
    run: u64,
    seq: u64,
    snap: Snapshot,
    samples: VecDeque<Sample>,
}
impl Recorder {
    fn new() -> Self {
        Self {
            run: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64),
            seq: 0,
            snap: Snapshot::default(),
            samples: VecDeque::new(),
        }
    }
    fn sample(&mut self) {
        self.snap = Snapshot::collect(&self.snap, 1, &Prefs::default(), true);
        self.push(SystemTime::now());
    }
    fn push(&mut self, at: SystemTime) {
        // CPU needs two readings, so the first one has no rates to keep.
        if self.snap.devices[1].first().is_none_or(|d| d.primary < 0.) {
            return;
        }
        while self
            .samples
            .front()
            .is_some_and(|s| at.duration_since(s.at).is_ok_and(|age| age > KEEP))
            || self.samples.len() >= 1800
        {
            self.samples.pop_front();
        }
        self.seq += 1;
        self.samples.push_back(Sample {
            seq: self.seq,
            at,
            clock: mac::clock(),
            top: timeline::busiest(&self.snap),
            values: self
                .snap
                .devices
                .iter()
                .flatten()
                .map(|d| (d.key.clone(), d.primary, d.secondary))
                .collect(),
        });
    }
    fn reply(&self, run: u64, after: u64, now: SystemTime) -> String {
        let after = if run == self.run { after } else { 0 };
        let mut o = format!("{PROTOCOL}\t{}\n", self.run);
        for (page, d) in self
            .snap
            .devices
            .iter()
            .enumerate()
            .flat_map(|(i, list)| list.iter().map(move |d| (i, d)))
        {
            let (key, name) = (field(&d.key), field(&d.name));
            let _ = writeln!(
                o,
                "d\t{page}\t{key}\t{name}\t{}\t{}",
                d.primary, d.secondary
            );
            for (name, value) in &d.details {
                let _ = writeln!(o, "i\t{}\t{}", field(name), field(value));
            }
            for m in &d.meters {
                let (name, detail) = (field(&m.label), field(&m.detail));
                let _ = writeln!(o, "m\t{name}\t{detail}\t{}", m.fraction);
            }
        }
        for v in &self.snap.cores {
            let _ = writeln!(o, "c\t{v}");
        }
        for s in self.samples.iter().filter(|s| s.seq > after) {
            let age = now.duration_since(s.at).unwrap_or_default().as_millis();
            let _ = writeln!(o, "s\t{}\t{age}\t{}", s.seq, field(&s.clock));
            for (key, a, b) in &s.values {
                let _ = writeln!(o, "v\t{}\t{a}\t{b}", field(key));
            }
            for (id, name, cpu) in &s.top {
                let _ = writeln!(o, "p\t{}\t{}\t{}\t{cpu}", id.0, id.1, field(name));
            }
        }
        o.push_str("end\n");
        o
    }
}
fn field(s: &str) -> String {
    s.replace(|c: char| c.is_control(), " ")
}

#[derive(Default)]
struct Reply {
    run: u64,
    snap: Snapshot,
    samples: Vec<Received>,
}
struct Received {
    seq: u64,
    age: Duration,
    clock: String,
    top: Vec<(Id, String, f64)>,
    values: Vec<(String, f64, f64)>,
}
fn decode(text: &str) -> Option<Reply> {
    let mut lines = text.strip_suffix("end\n")?.lines();
    let run = lines.next()?.strip_prefix(PROTOCOL)?.strip_prefix('\t')?;
    let mut r = Reply {
        run: run.parse().ok()?,
        ..Reply::default()
    };
    let number = |s: &str| s.parse::<f64>().ok().filter(|n| n.is_finite());
    let mut page = 0;
    for line in lines {
        let f: Vec<_> = line.split('\t').collect();
        match f[..] {
            ["d", i, key, name, a, b] => {
                page = i.parse().ok().filter(|i| (1..=6).contains(i))?;
                r.snap.devices[page].push(Device {
                    key: key.into(),
                    name: name.into(),
                    primary: number(a)?,
                    secondary: number(b)?,
                    ..Device::default()
                })
            }
            ["i", name, value] => r.snap.devices[page]
                .last_mut()?
                .details
                .push((name.into(), value.into())),
            ["m", name, detail, fraction] => r.snap.devices[page].last_mut()?.meters.push(Meter {
                label: name.into(),
                detail: detail.into(),
                fraction: number(fraction)?.clamp(0., 1.) as f32,
            }),
            ["c", v] => r.snap.cores.push(number(v)?),
            ["s", seq, age, clock] => r.samples.push(Received {
                seq: seq.parse().ok()?,
                age: Duration::from_millis(age.parse().ok()?),
                clock: clock.into(),
                top: vec![],
                values: vec![],
            }),
            ["v", key, a, b] => {
                r.samples
                    .last_mut()?
                    .values
                    .push((key.into(), number(a)?, number(b)?))
            }
            ["p", pid, start, name, cpu] => r.samples.last_mut()?.top.push((
                (pid.parse().ok()?, start.parse().ok()?),
                name.into(),
                number(cpu)?,
            )),
            _ => return None,
        }
    }
    Some(r)
}

// Odd while sharing. Each change retires the thread started for the previous value.
static SHARING: AtomicU64 = AtomicU64::new(0);
static STATUS: Mutex<String> = Mutex::new(String::new());
pub fn share(on: bool) {
    let turn = SHARING.load(Ordering::SeqCst);
    if (turn % 2 == 1) == on {
        return;
    }
    SHARING.store(turn + 1, Ordering::SeqCst);
    if on {
        set_status("Connecting to Tailscale…".into());
        thread::spawn(move || serve(turn + 1));
    }
}
pub fn status() -> String {
    STATUS.lock().unwrap().clone()
}
fn set_status(s: String) {
    *STATUS.lock().unwrap() = s
}
fn serve(turn: u64) {
    let current = || SHARING.load(Ordering::SeqCst) == turn;
    let mut recorder = Recorder::new();
    let mut next = Instant::now();
    let mut asked: Option<Instant> = None;
    let mut allowed: Vec<IpAddr> = vec![];
    let mut listener: Option<TcpListener> = None;
    let mut address = None;
    let (send, found) = mpsc::channel();
    while current() {
        if Instant::now() >= next {
            next = Instant::now() + STEP;
            recorder.sample();
        }
        let due = if listener.is_some() {
            RECHECK
        } else {
            STEP * 3
        };
        if asked.is_none_or(|t| t.elapsed() >= due) {
            asked = Some(Instant::now());
            // Tailscale can be slow on a busy Mac, when samples matter most.
            let send = send.clone();
            thread::spawn(move || send.send(tailnet()));
        }
        if let Ok(found) = found.try_recv() {
            // Any failure leaves nobody allowed until Tailscale answers again.
            allowed.clear();
            let ready = found.and_then(|(me, peers)| {
                if address != Some(me.ips[0]) || listener.is_none() {
                    listener = None;
                    let l = TcpListener::bind((me.ips[0], PORT))
                        .and_then(|l| l.set_nonblocking(true).map(|_| l))
                        .map_err(|e| format!("Port {PORT} is unavailable: {e}"))?;
                    address = Some(me.ips[0]);
                    listener = Some(l);
                }
                allowed = peers.into_iter().flat_map(|p| p.ips).collect();
                Ok(format!(
                    "Shared as {} with your Tailscale devices.",
                    me.name
                ))
            });
            if !current() {
                return;
            }
            set_status(ready.unwrap_or_else(|e| e));
        }
        let wait = next.saturating_duration_since(Instant::now());
        let Some(l) = &listener else {
            thread::sleep(wait);
            continue;
        };
        if mac::readable(l.as_raw_fd(), wait)
            && let Ok((stream, from)) = l.accept()
            && current()
            && allowed.contains(&from.ip())
        {
            let _ = answer(stream, &recorder);
        }
    }
}
fn answer(mut stream: TcpStream, recorder: &Recorder) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut line = [0; 96];
    let mut n = 0;
    while !line[..n].contains(&b'\n') {
        let read = stream.read(&mut line[n..])?;
        if read == 0 {
            return Ok(());
        }
        n += read;
    }
    // Anything else, including a browser's HTTP request, gets no reply.
    let request = std::str::from_utf8(&line[..n])
        .ok()
        .and_then(|s| s.strip_prefix(PROTOCOL)?.trim().split_once(' '))
        .and_then(|(run, after)| Some((run.parse().ok()?, after.parse().ok()?)));
    if let Some((run, after)) = request {
        stream.write_all(recorder.reply(run, after, SystemTime::now()).as_bytes())?;
    }
    Ok(())
}
fn fetch(to: SocketAddr, run: u64, after: u64) -> Result<Reply, State> {
    let get = || -> io::Result<Vec<u8>> {
        let mut stream = TcpStream::connect_timeout(&to, Duration::from_secs(2))?;
        stream.set_read_timeout(Some(Duration::from_secs(4)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        stream.write_all(format!("{PROTOCOL} {run} {after}\n").as_bytes())?;
        let mut data = Vec::new();
        stream.take(MAX_REPLY).read_to_end(&mut data)?;
        Ok(data)
    };
    let data = get().map_err(|e| {
        if e.kind() == io::ErrorKind::ConnectionRefused {
            State::Closed
        } else {
            State::Silent
        }
    })?;
    if data.is_empty() {
        return Err(State::Refused);
    }
    std::str::from_utf8(&data)
        .ok()
        .and_then(decode)
        .ok_or(State::Unreadable)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Waiting,
    Live,
    Closed,
    Silent,
    Refused,
    Unreadable,
}
#[derive(Default)]
pub struct Machine {
    pub peer: Peer,
    pub state: State,
    pub readings: Readings,
    run: u64,
    seq: u64,
    pub answered: Option<(Instant, SystemTime)>,
    fetching: bool,
    tried: Option<Instant>,
}
impl Machine {
    pub fn live(&self) -> bool {
        self.peer.online && self.state == State::Live
    }
    pub fn status(&self) -> String {
        let problem = if !self.peer.online {
            "Offline"
        } else {
            match self.state {
                State::Live => return "Connected".into(),
                State::Waiting => "Connecting…",
                State::Closed => "Not sharing",
                State::Silent => "Not responding",
                State::Refused => "Refused this Mac",
                State::Unreadable => "Needs the same Taskline version",
            }
        };
        match self.answered.and_then(|(_, at)| at.elapsed().ok()) {
            Some(age) => format!(
                "{problem}   ·   Last reading {} ago",
                duration(age.as_secs() as i64)
            ),
            None => problem.into(),
        }
    }
    /// The sample to continue from, or zero for everything after this Mac slept.
    fn cursor(&self) -> (u64, u64) {
        let awake = self.answered.is_some_and(|(at, wall)| {
            wall.elapsed()
                .is_ok_and(|w| w < KEEP && w.abs_diff(at.elapsed()) < Duration::from_secs(5))
        });
        if awake { (self.run, self.seq) } else { (0, 0) }
    }
    fn apply(&mut self, asked: (u64, u64), mut reply: Reply, now: Instant) {
        let r = &mut self.readings;
        if reply.run != asked.0 || asked.1 == 0 {
            r.history.clear();
            r.timeline.frames.clear();
            self.seq = 0;
        }
        self.run = reply.run;
        for s in reply.samples {
            let Some(mut at) = now.checked_sub(s.age) else {
                continue;
            };
            if let Some(last) = r.timeline.frames.back() {
                // Network jitter must not reorder samples.
                at = at.max(last.at + Duration::from_millis(1))
            }
            self.seq = s.seq;
            for (key, a, b) in s.values {
                r.history.entry(key).or_default().push_back((at, a, b))
            }
            r.timeline.frames.push_back(Frame {
                at,
                clock: s.clock,
                top: s.top,
            })
        }
        let old = |at: Instant| now.saturating_duration_since(at) > KEEP;
        while r.timeline.frames.front().is_some_and(|f| old(f.at)) {
            r.timeline.frames.pop_front();
        }
        r.history.retain(|_, v| {
            while v.front().is_some_and(|s| old(s.0)) {
                v.pop_front();
            }
            !v.is_empty()
        });
        reply.snap.when = r.timeline.frames.back().map(|f| f.at);
        r.snap = Arc::new(reply.snap);
        self.state = State::Live;
        self.answered = Some((now, SystemTime::now()));
    }
}
#[derive(Default)]
pub struct Fleet {
    pub machines: Vec<Machine>,
    pub me: String,
    pub problem: String,
    checked: Option<Instant>,
    checking: bool,
}
impl Fleet {
    fn merge(&mut self, found: Result<(Peer, Vec<Peer>), String>) {
        match found {
            Ok((me, peers)) => {
                self.me = me.name;
                self.problem.clear();
                let mut old = std::mem::take(&mut self.machines);
                for peer in peers.into_iter().filter(|p| p.mac) {
                    let mut m = old
                        .iter()
                        .position(|m| m.peer.name == peer.name)
                        .map(|i| old.swap_remove(i))
                        .unwrap_or_default();
                    if peer.online && !m.peer.online {
                        m.tried = None
                    }
                    m.peer = peer;
                    self.machines.push(m)
                }
                self.machines.sort_by(|a, b| a.peer.name.cmp(&b.peer.name))
            }
            Err(e) => self.problem = e,
        }
    }
}
impl Taskline {
    pub fn remote(&self) -> Option<&Machine> {
        let name = self.machine.as_ref()?;
        self.fleet.machines.iter().find(|m| m.peer.name == *name)
    }
    /// Readings for the Mac on screen.
    pub fn view(&self) -> &Readings {
        self.remote().map_or(&self.local, |m| &m.readings)
    }
    pub fn view_mut(&mut self) -> &mut Readings {
        let index = self.machine.as_ref().and_then(|name| {
            self.fleet
                .machines
                .iter()
                .position(|m| m.peer.name == *name)
        });
        match index {
            Some(i) => &mut self.fleet.machines[i].readings,
            None => &mut self.local,
        }
    }
    /// Seconds between samples of the Mac on screen.
    pub fn step(&self) -> f32 {
        if self.remote().is_some() {
            STEP.as_secs_f32()
        } else {
            self.p.interval as f32
        }
    }
    pub fn open(&mut self, machine: Option<String>, page: usize, cx: &mut Context<Self>) {
        self.watch(machine);
        self.goto(page, cx);
        self.poll(cx)
    }
    pub fn watch(&mut self, machine: Option<String>) {
        if self.machine != machine {
            self.view_mut().timeline.clear_cursor();
            self.paused = false;
            self.machine = machine
        }
    }
    pub fn poll(&mut self, cx: &mut Context<Self>) {
        let wanted = self.page == FLEET || self.machine.is_some();
        if !wanted || unsafe { mac::visible() == 0 } {
            return;
        }
        if !self.fleet.checking && self.fleet.checked.is_none_or(|t| t.elapsed() >= RECHECK) {
            self.fleet.checking = true;
            let task = cx.background_spawn(async { tailnet() });
            cx.spawn(async move |this, cx| {
                let found = task.await;
                let _ = this.update(cx, |s, cx| {
                    s.fleet.checking = false;
                    s.fleet.checked = Some(Instant::now());
                    s.fleet.merge(found);
                    if s.machine.is_some() && s.remote().is_none() {
                        s.watch(None);
                        s.message = "That Mac left your tailnet.".into()
                    }
                    s.poll(cx);
                    cx.notify()
                });
            })
            .detach();
        }
        let frozen = self.machine.clone().filter(|_| self.paused);
        for m in &mut self.fleet.machines {
            let every = match m.state {
                State::Waiting | State::Live => Duration::from_millis(900),
                _ => STEP * 5,
            };
            if !m.peer.online
                || m.fetching
                || Some(&m.peer.name) == frozen.as_ref()
                || m.tried.is_some_and(|t| t.elapsed() < every)
            {
                continue;
            }
            m.fetching = true;
            m.tried = Some(Instant::now());
            let name = m.peer.name.clone();
            let to = SocketAddr::new(m.peer.ips[0], PORT);
            let asked = m.cursor();
            let task = cx.background_spawn(async move { fetch(to, asked.0, asked.1) });
            cx.spawn(async move |this, cx| {
                let reply = task.await;
                let _ = this.update(cx, |s, cx| {
                    let frozen = s.paused && s.machine.as_ref() == Some(&name);
                    let Some(m) = s.fleet.machines.iter_mut().find(|m| m.peer.name == name) else {
                        return;
                    };
                    m.fetching = false;
                    match reply {
                        // Resuming asks again from the same sample.
                        Ok(_) if frozen => {}
                        Ok(reply) => {
                            m.apply(asked, reply, Instant::now());
                            if !s.p.fleet.contains(&name) {
                                s.p.fleet.push(name);
                                mac::save(s.p.encode())
                            }
                        }
                        Err(state) => m.state = state,
                    }
                    cx.notify()
                });
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorder(cpu: &[f64]) -> (Recorder, SystemTime) {
        let mut r = Recorder::new();
        let start = SystemTime::now() - Duration::from_secs(60);
        for (i, cpu) in cpu.iter().enumerate() {
            r.snap = Snapshot::default();
            r.snap.cores = vec![*cpu, 0.];
            r.snap.devices[1].push(Device {
                key: "cpu".into(),
                name: "Apple\tM5".into(),
                primary: *cpu,
                secondary: -1.,
                details: vec![("Load".into(), "1\n2".into())],
                meters: vec![],
            });
            let mut p = Process {
                id: (40 + i as i32, 7),
                name: "cargo".into(),
                command: "cargo --token secret".into(),
                title: "private window".into(),
                owner: "someone".into(),
                ..Default::default()
            };
            p.values[0] = *cpu;
            r.snap.tasks.push(p);
            r.push(start + STEP * i as u32);
        }
        (r, start)
    }
    #[test]
    fn a_viewer_catches_up_without_gaps_or_private_details() {
        let (mut host, start) = recorder(&[10., 90.]);
        let text = host.reply(0, 0, start + Duration::from_secs(12));
        for private in ["secret", "private window", "someone"] {
            assert!(!text.contains(private))
        }
        let mut m = Machine::default();
        let now = Instant::now() + Duration::from_secs(2000);
        m.apply((0, 0), decode(&text).unwrap(), now);
        let frames = &m.readings.timeline.frames;
        assert_eq!(frames[0].at, now - Duration::from_secs(12));
        assert_eq!(frames[1].top, [((41, 7), "cargo".into(), 90.)]);
        assert_eq!(m.readings.snap.devices[1][0].name, "Apple M5");
        assert_eq!(m.readings.snap.when, Some(frames[1].at));

        // The next request returns only what is new.
        host.push(start + STEP * 2);
        let asked = m.cursor();
        let next = decode(&host.reply(asked.0, asked.1, start + STEP * 2)).unwrap();
        assert_eq!(next.samples.len(), 1);
        m.apply(asked, next, now);
        assert_eq!(m.readings.history["cpu"].len(), 3);

        // A relaunched host starts over instead of mixing two runs.
        let (host, start) = recorder(&[5.]);
        let asked = m.cursor();
        let next = decode(&host.reply(asked.0, asked.1, start)).unwrap();
        m.apply(asked, next, now);
        assert_eq!(m.readings.history["cpu"].len(), 1);
    }
    #[test]
    fn damaged_replies_are_rejected() {
        let (host, start) = recorder(&[10.]);
        let good = host.reply(0, 0, start);
        assert!(decode(&good).is_some());
        for bad in [
            good.replace("end\n", ""),
            good.replace("taskline 1", "taskline 2"),
            good.replace("d\t1\t", "d\t99\t"),
            good.replace("c\t10", "c\tNaN"),
            good.replace("c\t10", "x\t10"),
            "i\ta\tb\nend\n".into(),
        ] {
            assert!(decode(&bad).is_none(), "{bad}")
        }
    }
    #[test]
    fn only_untagged_devices_of_the_same_user_are_peers() {
        let node = |name: &str, user: u8, extra: &str| {
            format!(
                r#"{{"DNSName":"{name}.tail.ts.net.","UserID":{user},"OS":"macOS","Online":true,"TailscaleIPs":["100.64.0.{user}","fd7a::{user}"]{extra}}}"#
            )
        };
        let status = |state: &str| {
            format!(
                r#"{{"BackendState":"{state}","Self":{},"Peer":{{"a":{},"b":{},"c":{},"d":{}}}}}"#,
                node("me", 1, ""),
                node("mini", 1, ""),
                node("colleague", 2, ""),
                node("server", 1, r#","Tags":["tag:ci"]"#),
                node("shared", 1, r#","ShareeNode":true"#),
            )
        };
        let (me, peers) = parse_peers(&mac::tailnet(status("Running").as_bytes())).unwrap();
        assert_eq!(me.name, "me");
        assert_eq!(me.ips.len(), 2);
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].name, "mini");
        for off in [status("Stopped"), "{}".into(), "nonsense".into()] {
            assert!(parse_peers(&mac::tailnet(off.as_bytes())).is_none())
        }
    }
    #[test]
    fn the_socket_answers_taskline_and_ignores_browsers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = listener.local_addr().unwrap();
        let host = thread::spawn(move || {
            let (host, _) = recorder(&[10., 20.]);
            for _ in 0..2 {
                assert!(mac::readable(listener.as_raw_fd(), Duration::from_secs(5)));
                let _ = answer(listener.accept().unwrap().0, &host);
            }
        });
        assert_eq!(fetch(to, 0, 0).ok().unwrap().samples.len(), 2);
        let mut browser = TcpStream::connect(to).unwrap();
        browser.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut reply = vec![];
        let _ = browser.read_to_end(&mut reply);
        assert!(reply.is_empty());
        host.join().unwrap();
        assert_eq!(fetch(to, 0, 0).err(), Some(State::Closed));
    }
}
