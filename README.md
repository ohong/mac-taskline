# Taskline for Mac

A native macOS task manager built in Rust and [GPUI](https://www.gpui.rs/). This is an independent port of [omarchy-taskline](https://github.com/Foxems/omarchy-taskline) by **Foxems**, based on version 0.3.4.

[Download for Mac](https://github.com/ohong/mac-taskline/releases/latest/download/Taskline.dmg) · [Explore the app](https://ohong.github.io/mac-taskline/) · [Release notes and checksums](https://github.com/ohong/mac-taskline/releases/latest)

![Taskline showing grouped apps and hardware history with sample data](docs/view-0.png)

## Install

The universal build targets macOS 13 or later on Apple silicon and Intel. Open **Taskline.dmg**, drag Taskline to Applications, eject the disk image and open Taskline from Applications. A [ZIP download](https://github.com/ohong/mac-taskline/releases/latest/download/Taskline.zip) is also available. The pulse icon in the menu bar shows quick readings and opens each page. Close the window to keep the menu item available. Press ⌘Q to quit.

Taskline 0.2.0 is signed by **Little Ermine LLC** with Developer ID and notarized by Apple. If you downloaded 0.1.0, quit it with ⌘Q and replace the app with the new download. You can compare either download’s SHA-256 digest with the [release checksums](https://github.com/ohong/mac-taskline/releases/download/v0.2.0/SHA256SUMS).

## Menu bar and history

Open the pulse menu to see the three busiest apps by CPU, including their helpers. Select one to open its expanded group. Settings → Menu bar lets you replace the icon with live CPU or memory usage. Either reading keeps hardware sampling active while hidden.

On CPU, choose **Inspect peak** or click a point on the graph. Drag to scrub, use ← and → to step through samples, and press Space on a chart to resume. Hover previews a reading. The selected time follows you across hardware pages and Processes, where historical rows are read-only. The five busiest sampled processes can still appear after they quit. A process that starts and exits between samples can be missed.

Choose **Record 10 min** on CPU before reproducing a slowdown. The menu bar shows REC while Taskline collects process history across pages and while hidden. Stop recording, pause or inspect a point to end recording early. The rolling history stays in memory and disappears on quit.

<details>
<summary>Watch a CPU spike replay with sample data</summary>

![Selecting a CPU peak, stepping through nearby samples and opening the read-only Processes view](docs/replay.gif)

</details>

## Fleet

See every Mac you own in one window, over the [Tailscale](https://tailscale.com/) network you already run. There is no server or extra account.

1. Install Taskline on each Mac and sign in to Tailscale as the same user.
2. On each Mac, turn on **Settings → Share with my Tailscale devices**.
3. Open **Fleet** or press ⌘0.

Each row shows CPU, memory and GPU use, the busiest process, cores left idle over the last minute and available memory. Select a Mac to open its performance pages. **Inspect peak** and the history controls work there too, covering up to 15 minutes from before you opened Fleet. Processes lists the five busiest on that Mac. Ending tasks, startup items and services stay local to each Mac.

Sharing is off by default. While it is on:

- Other devices owned by your Tailscale user can read hardware counters and the name, PID and CPU use of the five busiest processes. Command lines, window titles and process owners are never sent.
- Taskline listens only on this Mac’s Tailscale address, TCP port 8275. Other users, tagged devices and devices shared into your tailnet get no answer. If you use restrictive access rules, allow that port between your devices.
- Turning it off applies immediately. A device you remove from Tailscale loses access within about 35 seconds.
- Taskline samples every 2 seconds while hidden. History stays in memory and starts over when Taskline relaunches.

A sleeping, disconnected or signed-out Mac stays listed with the age of its last reading. Taskline must be running in a signed-in session to answer, so add it to your login items on a Mac you leave unattended.

## Appearance

Open **Settings** with **⌘,** and choose **System**, **Light**, **Dark** or **Omarchy**. System follows your Mac. The first three use an AppKit Liquid Glass sidebar when built with the macOS 26 SDK or later and run on macOS 26 or later. Older systems, Reduce Transparency and Increase Contrast use a solid sidebar. The process table always stays opaque.

Omarchy uses the original’s dark palette, compact monospace rows and colored usage bars. CPU, memory and GPU bars show the share of the whole machine. Switching themes preserves your columns, filters and sampling interval.

## Find a task

Type a process name, PID, owner or available window title. Enable **Apps** to group workers under their nearest application, **Mine only** to filter by owner, or **This Space** for apps with an onscreen window. Click a group to expand it. Pause freezes the readings and row order.

Click a heading to sort. Drag headings to reorder columns, drag their edges to resize, and scroll horizontally to see more. The name stays pinned. Right-click a heading to show or hide columns, or choose **Columns** to change the layout in Settings. Command lines are opt-in because arguments may contain secrets.

Right-click a row to switch apps, copy its PID or see available actions. Select an individual process for parent, thread and age details. **End task** sends SIGTERM. **Force quit** sends SIGKILL and may lose unsaved changes. Both require confirmation. Cancel is selected first; press Tab, then Return to confirm from the keyboard. Taskline checks the real and effective user IDs and start time immediately before signaling one PID. Other users' processes and core session processes are protected. macOS does not provide Linux's atomic pidfd signaling guarantee.

| Shortcut | Action |
| --- | --- |
| ⌘F or Ctrl-F | Select the search text |
| Tab / Shift-Tab | Move focus between controls |
| Shift-← / Shift-→ | Select text while searching |
| ← / → on a graph | Step through samples |
| Space on a graph | Pause or resume |
| ↑ / ↓, Page Up / Down, Home / End | Select a row |
| ← / → | Collapse or expand a group |
| Return | Select the first match, toggle a group or activate the app |
| Shift-F10 | Open the selected row’s actions |
| Delete | Request termination |
| Esc | Cancel, clear search, go back or hide |
| ⌘1 through ⌘9 | Open Processes through Services |
| ⌘0 | Fleet |
| ⌘, | Settings |
| ⇧⌘T | Show Processes globally when enabled in Settings |

Launchers can open a page with `open taskline://cpu`. Supported destinations are `processes`, `cpu`, `memory`, `gpu`, `disk`, `network`, `battery`, `startup`, `services`, `settings` and `fleet`. Any other text filters Processes, for example `open taskline://firefox`. On a fresh launch, a positional argument also accepts a page or search, for example `/Applications/Taskline.app/Contents/MacOS/Taskline Safari`.

## Startup and services

**Startup** changes the next login. Taskline can toggle conventional session login apps and eligible plists in your Library’s LaunchAgents folder. It remembers the paths of login apps you disable so you can add them back. Restoring adds an app at the end of the login list. Use **Open Login Items** for background items controlled by their registering app. Enabling a launch agent allows it to load. Its own launch conditions determine when it runs.

**Services** lists loaded launchd jobs. Filter by failure or switch to a read-only system view. Start, restart or request a stop for a job backed by a matching, user-owned LaunchAgent. Each change requires confirmation. KeepAlive jobs may start again. Refresh to check the result. Taskline does not request administrator privileges.

## Reading the numbers

- Sampling runs off the UI thread every 1, 2 or 5 seconds. Charts keep up to 15 minutes in memory. Processes, CPU, the open quick menu and timed recordings scan PIDs. Samples without process data are labeled. Startup and Services reload their lists on entry, refresh or action. By default, hiding or minimizing the window stops periodic sampling until the window or quick menu opens.
- CPU percentages are fractions of the whole machine. One fully occupied thread on a ten-thread CPU is about 10%. The CPU page also shows each logical processor.
- Memory usage combines app, wired and compressed memory. Memory pressure appears when macOS reports it. Process rows prefer physical footprint and fall back to resident memory when necessary. Sampling times and accounting can differ from Activity Monitor.
- Disk rates come from storage-driver counters. Mean service time divides total I/O time by completed operations. Per-process I/O uses macOS resource accounting and can differ from physical throughput. Concurrent I/O prevents deriving true drive busy time from these counters.
- Network totals use active Ethernet and Wi-Fi interfaces. The optional process columns sample `nettop` byte counters. They can include local traffic and exclude short-lived connections. A dash means no measurement or no prior sample for a rate.
- GPU data depends on driver counters. The optional process column estimates activity from changes in accumulated client GPU time. Apple silicon uses unified memory. Taskline does not infer per-process VRAM, GPU thermals or clock speeds from unrelated counters. Battery appears only when the driver exposes it.
- Spaces are approximated with visible windows. macOS may withhold titles and protected process details. Taskline activates the owning application. Detached workers, hidden windows and windows on other desktops may not be attributable.
- Measurements stay on your Mac unless you turn on sharing, which answers only your own Tailscale devices. Taskline has no analytics or account. Preferences live in the `com.github.ohong.mac-taskline` defaults domain. The screenshots on this page and the website use sample data.

## Build from source

Install a current stable Rust toolchain and Xcode command line tools. The project uses GPUI’s macOS font backend and runtime Metal shaders. No separate Metal compiler is required.

```sh
git clone https://github.com/ohong/mac-taskline.git
cd mac-taskline
scripts/build.sh
open target/Taskline.app
```

For the universal ZIP, install both targets with `rustup target add aarch64-apple-darwin x86_64-apple-darwin` and run `scripts/build.sh universal`. The package includes third-party notices. The build writes the app, Taskline.zip and SHA256SUMS into target.

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked -- --test-threads=1
```

The tests measure live macOS counters and signal only sleep processes they start. The optional `cargo test --release --locked disposable_launch_agent -- --ignored` check requires a GUI login. It creates a temporary job in your LaunchAgents folder, starts, restarts and stops it, then unloads it and removes the test plist.

## Developer ID releases

Run `scripts/archive.sh` to create a universal Xcode archive. Open the printed archive in Xcode Organizer, select **Distribute App**, choose direct distribution outside the Mac App Store and submit for notarization using the intended developer team. After Apple accepts the submission, export the notarized app.

Install [uv](https://docs.astral.sh/uv/) for the release-only `dmgbuild` tool. Run `scripts/release.sh /path/to/exported/Taskline.app TEAM_ID` with the publishing team’s ten-character ID. It checks the bundle version, architectures, Developer ID signature, team, stapled ticket and Gatekeeper assessment on the original app, the extracted ZIP and a copy from the mounted disk image. Publish only the verified DMG, ZIP and checksums from the directory it prints. The ZIP from `scripts/build.sh` is for local testing.

## Credits

[Foxems](https://github.com/Foxems) created the original [omarchy-taskline](https://github.com/Foxems/omarchy-taskline/tree/d6d3507d3f042016695c67474de5ef446b70dd57) for Omarchy. Taskline for Mac adapts its workflows to the macOS menu bar, Spaces and launchd. The landing page takes inspiration from [Quiet](https://quiet.md/) and uses an original landscape.

[MIT](LICENSE). The upstream notices for David Heinemeier Hansson and Foxems are retained. Dependencies and application icons shown in screenshots remain subject to their respective licenses and rights.
