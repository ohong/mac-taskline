use crate::mac;
use std::{collections::HashMap, fs, os::unix::fs::MetadataExt, process::Command};
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Login,
    Agent(u64, u64),
    ReadOnly,
}
#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub path: String,
    pub status: String,
    pub source: Source,
    pub failed: bool,
    pub enabled: bool,
}
impl Item {
    pub fn actions(&self, startup: bool) -> Vec<&'static str> {
        if self.source == Source::ReadOnly {
            return vec![];
        }
        if startup {
            return vec![if self.enabled { "Disable" } else { "Enable" }];
        }
        if self.status.starts_with("Running") {
            vec!["Restart", "Stop"]
        } else {
            vec!["Start"]
        }
    }
}
fn launchctl(args: &[&str]) -> Result<String, String> {
    use std::{
        io::Read,
        process::Stdio,
        thread,
        time::{Duration, Instant},
    };
    let mut child = Command::new("/bin/launchctl")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Drain both pipes while waiting. The system service list can exceed a pipe buffer.
    fn drain(mut pipe: impl Read) -> std::io::Result<Vec<u8>> {
        let mut data = Vec::new();
        pipe.read_to_end(&mut data)?;
        Ok(data)
    }
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let out = thread::scope(|scope| -> std::io::Result<std::process::Output> {
        let output = scope.spawn(move || drain(stdout));
        let errors = scope.spawn(move || drain(stderr));
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(std::process::Output {
                    status,
                    stdout: output.join().unwrap()?,
                    stderr: errors.join().unwrap()?,
                });
            }
            if start.elapsed() >= Duration::from_secs(5) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "launchctl timed out. Refresh to check the service state.",
                ));
            }
            thread::sleep(Duration::from_millis(10));
        }
    })
    .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
fn domain() -> String {
    format!("gui/{}", unsafe { mac::getuid() })
}
fn agents() -> HashMap<String, (String, Source, bool)> {
    let mut result = HashMap::new();
    for line in mac::launch_agents().lines() {
        let f: Vec<_> = line.split('\t').collect();
        if f.len() != 3 {
            continue;
        }
        let label = f[0];
        let path = f[1];
        let Ok(m) = fs::symlink_metadata(path) else {
            continue;
        };
        let allowed = m.is_file()
            && m.uid() == unsafe { mac::getuid() }
            && m.mode() & 0o022 == 0
            && !label.is_empty()
            && !label.starts_with("com.apple.")
            && !label.starts_with('-')
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c));
        let mut source = if allowed {
            Source::Agent(m.ino(), m.mtime_nsec() as u64)
        } else {
            Source::ReadOnly
        };
        if result.contains_key(label) {
            source = Source::ReadOnly
        }
        result.insert(label.into(), (path.into(), source, f[2] == "1"));
    }
    result
}
pub fn list(startup: bool, system: bool) -> Result<Vec<Item>, String> {
    let mut rows = vec![];
    let local = if system { HashMap::new() } else { agents() };
    if startup {
        for line in mac::logins(None, false).lines() {
            if let Some((flag, path)) = line.split_once('\t') {
                let name = path
                    .rsplit('/')
                    .next()
                    .unwrap_or(path)
                    .trim_end_matches(".app");
                rows.push(Item {
                    name: name.into(),
                    path: path.into(),
                    status: if flag == "1" { "Enabled" } else { "Disabled" }.into(),
                    source: Source::Login,
                    failed: false,
                    enabled: flag == "1",
                });
            }
        }
        let disabled = launchctl(&["print-disabled", &domain()]).ok();
        for (name, (path, source, off)) in local {
            let Some(disabled) = &disabled else {
                rows.push(Item {
                    name,
                    path,
                    status: "State unavailable".into(),
                    source: Source::ReadOnly,
                    failed: false,
                    enabled: false,
                });
                continue;
            };
            let enabled = disabled
                .lines()
                .find_map(|l| {
                    let (a, b) = l.trim().split_once(" => ")?;
                    (a.trim_matches('"') == name).then_some(b == "enabled")
                })
                .unwrap_or(!off);
            rows.push(Item {
                name,
                path,
                status: if enabled { "Enabled" } else { "Disabled" }.into(),
                source,
                failed: false,
                enabled,
            });
        }
    } else {
        let raw = if system {
            launchctl(&["print", "system"])?
        } else {
            launchctl(&["list"])?
        };
        let data = if system {
            raw.split_once("\n\tservices = {")
                .and_then(|(_, s)| s.split_once("\n\t}"))
                .ok_or("Unable to read launchd services")?
                .0
        } else {
            &raw
        };
        for line in data.lines() {
            let mut parts = line.split_whitespace();
            let (Some(pid), Some(code), Some(name)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if pid == "PID" {
                continue;
            }
            let running = pid.parse::<u32>().is_ok_and(|n| n > 0);
            let failed = !running && code.parse::<i32>().is_ok_and(|c| c != 0);
            let status = if running {
                format!("Running · {pid}")
            } else if failed {
                format!("Exit {code}")
            } else {
                "Idle".into()
            };
            let (path, source, _) = local.get(name).cloned().unwrap_or_else(|| {
                (
                    if system { "System" } else { "User session" }.into(),
                    Source::ReadOnly,
                    false,
                )
            });
            rows.push(Item {
                name: name.into(),
                path,
                status,
                source,
                failed,
                enabled: true,
            });
        }
    }
    rows.sort_by_cached_key(|r| (r.source != Source::Login, r.name.to_lowercase()));
    Ok(rows)
}
pub fn apply(item: &Item, action: &str) -> Result<(), String> {
    let startup = matches!(action, "Enable" | "Disable");
    if !item.actions(startup).contains(&action) {
        return Err("Action unavailable".into());
    }
    let fresh = list(startup, false)?;
    if !fresh.iter().any(|r| {
        r.name == item.name
            && r.source == item.source
            && r.path == item.path
            && r.status == item.status
    }) {
        return Err("Item changed. Refresh and try again.".into());
    }
    let target = format!("{}/{}", domain(), item.name);
    match item.source {
        Source::Login if startup => {
            if mac::logins(Some(&item.path), action == "Enable") == "ok" {
                Ok(())
            } else {
                Err("macOS declined the change. Use Login Items in System Settings.".into())
            }
        }
        Source::Agent(..) => {
            if !startup {
                let info = launchctl(&["print", &target])?;
                if !info
                    .lines()
                    .any(|l| l.trim().strip_prefix("path = ") == Some(&item.path))
                {
                    return Err("The loaded job does not match this LaunchAgent file.".into());
                }
            }
            let cmd = match action {
                "Enable" => vec!["enable", &target],
                "Disable" => vec!["disable", &target],
                "Start" => vec!["kickstart", &target],
                "Restart" => vec!["kickstart", "-k", &target],
                "Stop" => vec!["kill", "SIGTERM", &target],
                _ => return Err("Unknown action".into()),
            };
            launchctl(&cmd).map(|_| ())
        }
        _ => Err("Read-only".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "loads a temporary, manually started sleep job in the current GUI session"]
    fn disposable_launch_agent() {
        let label = format!("com.github.ohong.mac-taskline.test-{}", std::process::id());
        let target = format!("{}/{}", domain(), label);
        let path = format!(
            "{}/Library/LaunchAgents/{label}.plist",
            std::env::var("HOME").unwrap()
        );
        let mut file = fs::File::create_new(&path).unwrap();
        use std::io::Write;
        struct Cleanup(String, String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = launchctl(&["bootout", &self.0]);
                let _ = fs::remove_file(&self.1);
            }
        }
        let _cleanup = Cleanup(target.clone(), path.clone());
        write!(file,r#"<plist version="1.0"><dict><key>Label</key><string>{label}</string><key>ProgramArguments</key><array><string>/bin/sleep</string><string>60</string></array><key>ThrottleInterval</key><integer>1</integer></dict></plist>"#).unwrap();
        drop(file);
        launchctl(&["bootstrap", &domain(), &path]).unwrap();
        let read = || {
            list(false, false)
                .unwrap()
                .into_iter()
                .find(|r| r.name == label)
                .unwrap()
        };
        let wait = |running: bool, prior: &str| {
            for _ in 0..50 {
                let item = read();
                if item.status.starts_with("Running") == running && item.status != prior {
                    return item;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            panic!("launchd did not change state")
        };
        let idle = read();
        apply(&idle, "Start").unwrap();
        let first = wait(true, "");
        apply(&first, "Restart").unwrap();
        let second = wait(true, &first.status);
        assert!(apply(&first, "Stop").is_err());
        apply(&second, "Stop").unwrap();
        wait(false, "");
    }
}
