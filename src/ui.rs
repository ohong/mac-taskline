use super::*;
use std::time::Instant;

const SIDEBAR: f32 = 220.;
const SHARE_NOTE: &str = "Your own devices can see hardware readings and the names of the five busiest processes. Keeps sampling while hidden.";
const SYMBOLS: [&str; 11] = [
    "list.bullet",
    "cpu",
    "memorychip",
    "display",
    "internaldrive",
    "network",
    "battery.75",
    "play.fill",
    "gearshape.2",
    "gearshape",
    "desktopcomputer",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Theme {
    appearance: Appearance,
    dark: bool,
    glass: bool,
    ink: u32,
    muted: u32,
    accent: u32,
    on_accent: u32,
    border: u32,
    surface: u32,
    sidebar: u32,
    selection: u32,
    soft: u32,
    hover: u32,
    stripe: u32,
    red: u32,
    metrics: [u32; 7],
}
impl Theme {
    const LIGHT: Self = Self {
        appearance: Appearance::Light,
        dark: false,
        glass: false,
        ink: 0x1c1c1e,
        muted: 0x626269,
        accent: 0x0064d5,
        on_accent: 0xffffff,
        border: 0xdcdce0,
        surface: 0xffffff,
        sidebar: 0xf2f2f5,
        selection: 0xdcecff,
        soft: 0xededf0,
        hover: 0xe4e4e9,
        stripe: 0xf7f7f9,
        red: 0xc52d27,
        metrics: [
            0x0064d5, 0x007fa1, 0x23874c, 0x9650c8, 0xb25b06, 0x0064d5, 0x38811a,
        ],
    };
    const DARK: Self = Self {
        appearance: Appearance::Dark,
        dark: true,
        glass: false,
        ink: 0xf5f5f7,
        muted: 0xb0b0b8,
        accent: 0x70b6ff,
        on_accent: 0x081626,
        border: 0x424246,
        surface: 0x1d1d1f,
        sidebar: 0x29292c,
        selection: 0x193e65,
        soft: 0x343437,
        hover: 0x404045,
        stripe: 0x252527,
        red: 0xff746b,
        metrics: [
            0x70b6ff, 0x52ccf1, 0x4ed777, 0xcd91ff, 0xffad55, 0x70b6ff, 0xb2db5a,
        ],
    };
    const OMARCHY: Self = Self {
        appearance: Appearance::Omarchy,
        dark: true,
        glass: false,
        ink: 0xf7e0c7,
        muted: 0xbfa997,
        accent: 0xff8069,
        on_accent: 0x191718,
        border: 0x403737,
        surface: 0x221e1f,
        sidebar: 0x191718,
        selection: 0x3b2523,
        soft: 0x2e2929,
        hover: 0x393131,
        stripe: 0x221e1f,
        red: 0xff8069,
        metrics: [
            0xff8069, 0x79aaff, 0x65c798, 0xbb90e8, 0xff9f59, 0x51cedb, 0xc4dd82,
        ],
    };
    fn classic(self) -> bool {
        self.appearance == Appearance::Omarchy
    }
    fn radius(self, r: f32) -> Pixels {
        px(if self.classic() { 0. } else { r })
    }
    pub(super) fn resolve(appearance: Appearance) -> Self {
        const DARK_MODE: i32 = 1;
        const INCREASE_CONTRAST: i32 = 2;
        const GLASS_AVAILABLE: i32 = 4;
        let flags = unsafe { mac::display_options() };
        let mut t = match appearance {
            Appearance::Omarchy => Self::OMARCHY,
            Appearance::Dark => Self::DARK,
            Appearance::System if flags & DARK_MODE != 0 => Self::DARK,
            _ => Self::LIGHT,
        };
        t.appearance = appearance;
        t.glass = !t.classic() && flags & GLASS_AVAILABLE != 0;
        if flags & INCREASE_CONTRAST != 0 {
            t.border = t.muted;
            t.muted = t.ink;
        }
        t
    }
    pub(super) fn apply(self) {
        unsafe {
            mac::configure_window(
                (self.appearance == Appearance::System) as i32,
                self.dark as i32,
                self.glass as i32,
                SIDEBAR as f64,
            )
        }
    }
}
type Cx<'a> = Context<'a, Taskline>;
fn row() -> Div {
    div().flex().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn label(t: Theme, s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(t.muted))
        .child(s.into())
}
fn strong(s: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(s.into())
}
fn grow() -> Div {
    div().flex_1()
}
fn button(
    t: Theme,
    cx: &mut Cx,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    active: bool,
    click: impl Fn(&mut Taskline, &mut Cx) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .tab_index(0)
        .focus(|v| v.border_2().border_color(rgb(t.ink)))
        .flex_shrink_0()
        .h(px(28.))
        .px_3()
        .rounded(t.radius(14.))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .bg(rgb(if active && t.classic() {
            t.selection
        } else if active {
            t.accent
        } else {
            t.soft
        }))
        .text_color(rgb(if active && t.classic() {
            t.accent
        } else if active {
            t.on_accent
        } else {
            t.ink
        }))
        .cursor_pointer()
        .when(!active, |v| v.hover(|d| d.bg(rgb(t.hover))))
        .active(|d| d.opacity(0.68))
        .child(text.into())
        .on_click(cx.listener(move |s, _, w, cx| {
            s.focus.focus(w);
            click(s, cx);
            cx.notify()
        }))
}
fn toggle(
    t: Theme,
    cx: &mut Cx,
    id: &'static str,
    on: bool,
    click: impl Fn(&mut Taskline, &mut Cx) + 'static,
) -> Stateful<Div> {
    if t.classic() {
        return button(t, cx, id, if on { "On" } else { "Off" }, on, click);
    }
    row()
        .id(id)
        .tab_index(0)
        .focus(|v| v.border_2().border_color(rgb(t.ink)))
        .w(px(36.))
        .h(px(21.))
        .rounded_full()
        .px(px(2.))
        .cursor_pointer()
        .bg(rgb(if on {
            t.accent
        } else if t.dark {
            0x636366
        } else {
            0xb7b7bd
        }))
        .when(on, |v| v.justify_end())
        .active(|v| v.opacity(0.75))
        .child(
            div()
                .size(px(17.))
                .rounded_full()
                .shadow_sm()
                .bg(rgb(0xffffff)),
        )
        .on_click(cx.listener(move |s, _, w, cx| {
            s.focus.focus(w);
            click(s, cx);
            cx.notify()
        }))
}
fn meter(t: Theme, m: &Meter, color: u32) -> Div {
    col()
        .gap_1()
        .py_2()
        .child(
            row()
                .gap_3()
                .child(strong(m.label.clone()).flex_1().truncate())
                .child(label(t, m.detail.clone()).flex_shrink_0()),
        )
        .child(
            div().h(px(5.)).rounded_full().bg(rgb(t.border)).child(
                div()
                    .rounded_full()
                    .h_full()
                    .w(relative(m.fraction))
                    .bg(rgb(color)),
            ),
        )
}
fn section(s: &'static str) -> Div {
    strong(s).mt_4().mb_2().text_size(px(14.))
}
fn chart(
    t: Theme,
    samples: Vec<(f32, f32, f32)>,
    color: u32,
    big: bool,
    cursor: Option<f32>,
    gap: f32,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let at = |x: f32, y: f32| bounds.origin + point(px(x * w), px((1. - y) * h));
            if big {
                for i in 0..=4 {
                    window.paint_quad(fill(
                        Bounds::new(at(0., i as f32 / 4.), size(px(w), px(1.))),
                        rgb(t.border),
                    ));
                }
            }
            if let Some(x) = cursor {
                window.paint_quad(fill(
                    Bounds::new(at(x, 1.), size(px(1.), px(h))),
                    rgb(t.accent),
                ));
            }
            for second in [false, true] {
                let points: Vec<_> = samples
                    .iter()
                    .filter_map(|&(x, y, z)| {
                        let v = if second { z } else { y };
                        (v >= 0.).then(|| at(x, v.clamp(0., 1.)))
                    })
                    .collect();
                for points in points.chunk_by(|a, b| f32::from(b.x - a.x) <= gap * w) {
                    if points.len() < 2 {
                        continue;
                    }
                    let tint = if second {
                        if color == t.metrics[4] {
                            t.metrics[1]
                        } else {
                            t.metrics[4]
                        }
                    } else {
                        color
                    };
                    let mut area = PathBuilder::fill();
                    let mut line = PathBuilder::stroke(px(if big { 2. } else { 1.5 }));
                    line.move_to(points[0]);
                    area.move_to(point(points[0].x, at(0., 0.).y));
                    area.line_to(points[0]);
                    for &p in &points[1..] {
                        line.line_to(p);
                        area.line_to(p)
                    }
                    area.line_to(point(points.last().unwrap().x, at(0., 0.).y));
                    area.close();
                    if let Ok(path) = area.build() {
                        window.paint_path(path, rgba((tint << 8) | 0x20))
                    }
                    if let Ok(path) = line.build() {
                        window.paint_path(path, rgb(tint))
                    }
                }
            }
        },
    )
    .size_full()
}
impl Taskline {
    pub(super) fn update_theme(&mut self) -> bool {
        let next = Theme::resolve(self.p.appearance);
        if self.theme == next {
            return false;
        }
        self.theme = next;
        self.symbols.clear();
        next.apply();
        true
    }
    fn symbol(&mut self, name: &'static str, color: u32) -> Div {
        let mut icon = div().size(px(16.)).flex_shrink_0();
        if let std::collections::hash_map::Entry::Vacant(e) = self.symbols.entry((name, color))
            && let Some(im) = mac::symbol(name, color)
        {
            e.insert(im);
        }
        if let Some(im) = self.symbols.get(&(name, color)) {
            icon = icon.child(img(im.clone()).size_full());
        }
        icon
    }
    fn trace(
        &self,
        r: &timeline::Readings,
        d: &Device,
        i: usize,
        big: bool,
        step: f32,
    ) -> impl IntoElement + use<> {
        let t = self.theme;
        let span = if big { self.p.span } else { 60 } as f32;
        let now = r.snap.when.unwrap_or_else(Instant::now);
        let points: Vec<_> = r
            .history
            .get(&d.key)
            .into_iter()
            .flatten()
            .filter_map(|(at, a, b)| {
                let x = 1. - now.duration_since(*at).as_secs_f32() / span;
                (x >= 0.).then_some((x, *a as f32, *b as f32))
            })
            .collect();
        let max = if matches!(i, 4 | 5) {
            points.iter().fold(1f32, |m, (_, a, b)| m.max(*a).max(*b)) * 1.1
        } else {
            100.
        };
        chart(
            t,
            points
                .into_iter()
                .map(|(x, a, b)| (x, a / max, b / max))
                .collect(),
            t.metrics[i],
            big,
            r.timeline
                .cursor
                .or(r.timeline.hover)
                .filter(|_| big)
                .map(|at| 1. - now.duration_since(at).as_secs_f32() / span)
                .filter(|x| *x >= 0.),
            (step + 0.8) / span,
        )
    }
    fn nav(&mut self, cx: &mut Cx) -> Div {
        let t = self.theme;
        let mut nav = col()
            .w(px(SIDEBAR))
            .h_full()
            .flex_shrink_0()
            .when(!t.glass, |v| {
                v.bg(rgb(t.sidebar))
                    .border_r_1()
                    .border_color(rgb(t.border))
            })
            .pl(px(16.))
            .pr(px(8.))
            .pb(px(16.))
            .gap_1()
            .child(
                row()
                    .h(px(56.))
                    .flex_shrink_0()
                    .justify_end()
                    .pr_2()
                    .gap_2()
                    .child(self.symbol("waveform.path.ecg", t.accent))
                    .child(strong("Taskline").text_size(px(15.)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            );
        let remote = self.remote().is_some();
        for i in std::iter::once(FLEET).chain(0..FLEET) {
            let name = PAGES[i];
            if remote && matches!(i, 7 | 8) {
                continue;
            }
            let metric = (1..=6).contains(&i);
            if i == 6 && self.view().snap.when.is_some() && self.view().snap.devices[i].is_empty() {
                continue;
            }
            if i == 7 && t.classic() {
                nav = nav.child(grow())
            }
            if i == 1 || i == 7 {
                nav = nav.child(div().mx_2().my_1().h(px(1.)).bg(rgb(t.border)))
            }
            if i == 9 && !t.classic() {
                nav = nav.child(grow())
            }
            let color = if i == self.page {
                t.accent
            } else if metric {
                t.metrics[i]
            } else {
                t.ink
            };
            let mut b = row()
                .id(("nav", i))
                .tab_index(0)
                .focus(|v| v.border_2().border_color(rgb(t.ink)))
                .px_2()
                .when(t.classic(), |v| {
                    v.border_l_2().border_color(rgb(if i == self.page {
                        t.accent
                    } else {
                        t.sidebar
                    }))
                })
                .flex_shrink_0()
                .h(px(if metric {
                    44.
                } else if t.classic() && i == 0 {
                    42.
                } else {
                    32.
                }))
                .rounded(t.radius(10.))
                .gap_2()
                .when(i == self.page, |e| {
                    e.bg(rgb(t.selection)).text_color(rgb(t.accent))
                })
                .cursor_pointer()
                .when(i != self.page, |v| v.hover(|d| d.bg(rgb(t.hover))))
                .active(|v| v.opacity(0.7))
                .child(self.symbol(SYMBOLS[i], color))
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.focus.focus(w);
                    s.goto(i, cx)
                }));
            if metric {
                let reading = if let Some(time) = self.view().timeline.cursor {
                    self.view().snap.devices[i]
                        .first()
                        .and_then(|d| self.view().history.get(&d.key))
                        .and_then(|samples| samples.iter().rev().find(|v| v.0 == time))
                        .map(|(_, a, b)| Snapshot::format_reading(i, *a, *b))
                        .unwrap_or_else(|| "—".into())
                } else {
                    self.view().snap.reading(i)
                };
                b = b.child(col().flex_1().child(strong(name)).child(label(t, reading)));
                if let Some(device) = self.view().snap.devices[i].first() {
                    b = b.child(div().w(px(54.)).h(px(26.)).child(self.trace(
                        self.view(),
                        device,
                        i,
                        false,
                        self.step(),
                    )))
                }
            } else {
                b = b
                    .when(t.classic() && i == 0 && !remote, |v| {
                        v.child(col().child(strong(name)).child(label(
                            t,
                            format!("{} processes", self.view().snap.tasks.len()),
                        )))
                    })
                    .when(!t.classic() || i != 0 || remote, |v| v.child(strong(name)))
                    .when(i == FLEET && remote, |v| {
                        let name = self.machine.clone().unwrap_or_default();
                        v.child(grow()).child(label(t, name).truncate())
                    })
            }
            nav = nav.child(b)
        }
        nav
    }
    fn search(&mut self, cx: &mut Cx, wide: bool) -> Stateful<Div> {
        let t = self.theme;
        row()
            .id("search")
            .tab_index(0)
            .focus(|v| v.border_2().border_color(rgb(t.ink)))
            .h(px(29.))
            .map(|e| {
                if wide {
                    e.flex_1().min_w_0()
                } else {
                    e.w(px(216.))
                }
            })
            .bg(rgb(if wide { t.selection } else { t.stripe }))
            .px_2()
            .rounded(t.radius(14.))
            .gap_2()
            .border_1()
            .border_color(rgb(if self.searching || wide {
                t.accent
            } else {
                t.border
            }))
            .cursor(CursorStyle::IBeam)
            .on_click(cx.listener(|s, _, w, cx| {
                s.focus.focus(w);
                s.searching = true;
                s.selection = (s.query.len(), s.query.len());
                cx.notify()
            }))
            .child(self.symbol("magnifyingglass", t.muted))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_color(rgb(if self.query.is_empty() {
                        t.muted
                    } else {
                        t.ink
                    }))
                    .child(if self.searching {
                        let mut text = self.query.clone();
                        let selection = self.selected_text();
                        if selection.is_empty() {
                            text.insert(selection.start, '│');
                            StyledText::new(text)
                        } else {
                            StyledText::new(text).with_highlights([(
                                selection,
                                HighlightStyle {
                                    background_color: Some(rgb(t.accent).into()),
                                    color: Some(rgb(0xffffff).into()),
                                    ..Default::default()
                                },
                            )])
                        }
                    } else if self.query.is_empty() {
                        StyledText::new(if wide {
                            "Find an app or window title"
                        } else {
                            "Search   ⌘F"
                        })
                    } else {
                        StyledText::new(self.query.clone())
                    }),
            )
            .when(!self.query.is_empty(), |d| {
                d.child(button(t, cx, "clear", "×", false, |s, cx| {
                    cx.stop_propagation();
                    s.query.clear();
                    s.selection = (0, 0);
                    s.searching = false;
                    s.rebuild()
                }))
            })
    }
    fn toolbar(&mut self, cx: &mut Cx) -> Div {
        let t = self.theme;
        let remote = self.remote().filter(|_| self.page <= 6);
        let title = match remote {
            Some(m) => format!("{}   ·   {}", m.peer.name, PAGES[self.page]),
            None => PAGES[self.page].into(),
        };
        let trouble = remote.filter(|m| !m.live()).map(|m| m.status());
        let remote = remote.is_some();
        let mut bar = row()
            .flex_shrink_0()
            .h(px(60.))
            .when(t.classic(), |e| {
                e.bg(rgb(t.sidebar))
                    .border_b_1()
                    .border_color(rgb(t.border))
            })
            .px_5()
            .gap_2()
            .child(
                row()
                    .flex_1()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                    .child(strong(title).text_size(px(if t.classic() { 16. } else { 21. }))),
            );
        if t.classic()
            && let Some((_, up)) = self.view().snap.devices[1]
                .first()
                .and_then(|d| d.details.iter().find(|(k, _)| k == "Uptime"))
        {
            bar = bar.child(label(t, format!("Up {up}")));
        }
        if let Some(trouble) = trouble {
            bar = bar.child(label(t, trouble).text_color(rgb(t.red)));
        }
        if remote {
            let page = self.page;
            bar = bar.child(button(
                t,
                cx,
                "this-mac",
                "Show This Mac",
                false,
                move |s, cx| s.open(None, page, cx),
            ));
        }
        if matches!(self.page, 7 | 8) || (self.page == 0 && !t.classic() && !self.replaying()) {
            bar = bar.child(self.search(cx, false));
        }
        if self.page <= 6 {
            bar = bar.child(button(
                t,
                cx,
                "pause",
                if self.paused {
                    "Resume"
                } else if t.classic() {
                    "Ⅱ Pause"
                } else {
                    "Pause"
                },
                self.paused,
                |s, cx| s.pause(cx),
            ))
        }
        if matches!(self.page, 7 | 8) {
            bar = bar.child(button(t, cx, "refresh", "Refresh", false, |s, cx| {
                s.load(None, cx)
            }))
        }
        if self.page == 9 {
            bar = bar
                .child(button(t, cx, "reset", "Reset settings", false, |s, _| {
                    s.ask(Confirm::Reset)
                }))
                .child(button(t, cx, "done", "Done", false, |s, cx| {
                    s.goto(s.previous, cx)
                }))
        }
        bar
    }
    fn table_header(&self, i: usize, cx: &mut Cx) -> Stateful<Div> {
        let t = self.theme;
        let width = self.p.widths[i] as f32;
        let arrow = if self.p.sort != i {
            ""
        } else if self.p.desc {
            " ↓"
        } else {
            " ↑"
        };
        row()
            .id(("field", i))
            .tab_index(0)
            .focus(|v| v.border_2().border_color(rgb(t.ink)))
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .pl_2()
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(if self.p.sort == i { t.accent } else { t.muted }))
            .cursor_pointer()
            .hover(|e| e.bg(rgb(t.hover)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, _, _, cx| {
                    s.chooser = Some(0);
                    cx.notify()
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, _| {
                    s.moved = false;
                    s.drag = Some((i, e.position.x.into(), s.p.widths[i], false))
                }),
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                if !s.moved {
                    s.p.desc = if s.p.sort == i {
                        !s.p.desc
                    } else {
                        !matches!(i, NAME | 3 | 5..=9)
                    };
                    s.p.sort = i;
                    s.save();
                    cx.notify()
                }
            }))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .when(t.classic() && i != NAME, |v| v.text_right())
                    .child(format!("{}{arrow}", FIELDS[i])),
            )
            .child(
                div()
                    .id(("resize", i))
                    .w(px(8.))
                    .h(px(17.))
                    .border_r_1()
                    .border_color(rgb(t.border))
                    .cursor(CursorStyle::ResizeLeftRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            s.moved = true;
                            s.drag = Some((i, e.position.x.into(), s.p.widths[i], true))
                        }),
                    ),
            )
    }
    fn drag_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Cx) {
        let Some((i, x, width, resize)) = self.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        let dx = f32::from(e.position.x) - x;
        if dx.abs() < 3. {
            return;
        }
        self.moved = true;
        if resize {
            self.p.widths[i] = (width as f32 + dx).clamp(
                if i == NAME { 140. } else { 64. },
                if i == 6 { 1600. } else { 480. },
            ) as u32;
        } else if let Some(from) = self.p.cols.iter().position(|v| *v == i) {
            let to = (from as i32 + if dx > 0. { 1 } else { -1 })
                .clamp(0, self.p.cols.len() as i32 - 1) as usize;
            if from != to && dx.abs() > self.p.widths[self.p.cols[to]] as f32 * 0.5 {
                self.p.cols.swap(from, to);
                self.drag = Some((i, e.position.x.into(), width, false));
            }
        }
        cx.notify();
    }
    fn task_row(&mut self, ix: usize, cx: &mut Cx) -> Stateful<Div> {
        let t = self.theme;
        let a = &self.rows[ix];
        let id = a.id;
        let group = a.group > 0;
        let selected = self.selected == Some((id, group));
        let mut name = row()
            .w(px(self.p.widths[NAME] as f32))
            .flex_shrink_0()
            .gap_2()
            .pl(px(if a.child { 34. } else { 9. }))
            .pr_2()
            .overflow_hidden();
        if !a.child {
            name = name.child(
                label(
                    t,
                    if !group {
                        ""
                    } else if self.expanded.contains(&id) {
                        "⌄"
                    } else {
                        "›"
                    },
                )
                .w(px(10.))
                .text_size(px(16.)),
            )
        }
        if self.p.icons
            && a.app
            && let Some(icon) = self.icons.entry(id).or_insert_with(|| mac::icon(id.0))
        {
            name = name.child(img(icon.clone()).size(px(21.)))
        }
        name = name.child(
            div()
                .truncate()
                .when(group, |d| d.font_weight(FontWeight::MEDIUM))
                .child(a.name.clone()),
        );
        if group {
            name = name.child(label(t, a.group.to_string()))
        }
        let mut fields = row().overflow_hidden().flex_1();
        let mut inner = row().ml(px(-self.offset)).flex_shrink_0();
        for &i in &self.p.cols {
            let meter = match (t.classic(), i) {
                (true, 0) => Some((t.metrics[1], a.values[i] / 100.)),
                (true, 1) if self.local.snap.physical_memory > 0 => Some((
                    t.metrics[2],
                    a.values[i] / self.local.snap.physical_memory as f64,
                )),
                (true, 12) => Some((t.metrics[3], a.values[i] / 100.)),
                _ => None,
            };
            inner = inner.child(
                div()
                    .relative()
                    .when(t.classic(), |v| {
                        v.text_right().when_some(meter, |v, (color, fraction)| {
                            v.child(
                                div()
                                    .absolute()
                                    .right_0()
                                    .top_0()
                                    .h_full()
                                    .w(relative(fraction.clamp(0., 1.) as f32))
                                    .bg(rgba((color << 8) | 0x30)),
                            )
                        })
                    })
                    .w(px(self.p.widths[i] as f32))
                    .px_2()
                    .truncate()
                    .when(!t.classic() && i == 0 && a.values[0] >= 5., |d| {
                        d.text_color(rgb(t.accent))
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(a.idle(i), |d| d.opacity(0.45))
                    .child(a.text(i)),
            )
        }
        fields = fields.child(inner);
        row()
            .id(("task", ix))
            .h(px(self.p.appearance.row_height()))
            .w_full()
            .bg(rgb(if selected {
                t.selection
            } else if ix % 2 == 1 {
                t.stripe
            } else {
                t.surface
            }))
            .when(!selected, |d| d.hover(|d| d.bg(rgb(t.hover))))
            .cursor_pointer()
            .child(name)
            .child(fields)
            .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                s.selected = Some((id, group));
                s.searching = false;
                s.menu = None;
                s.message.clear();
                if group || e.click_count() == 2 {
                    s.choose(0, cx)
                }
                cx.notify()
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, _, _, cx| {
                    s.selected = Some((id, group));
                    s.menu = Some(0);
                    s.searching = false;
                    cx.notify()
                }),
            )
    }
    fn table_width(&self, w: &Window) -> f32 {
        let frame = if self.theme.classic() { 2. } else { 0. };
        (f32::from(w.viewport_size().width) - SIDEBAR - self.p.widths[NAME] as f32 - frame).max(0.)
    }
    fn processes(&mut self, w: &Window, cx: &mut Cx) -> Div {
        let t = self.theme;
        let viewport = self.table_width(w);
        let total = self.p.cols.iter().map(|i| self.p.widths[*i]).sum::<u32>() as f32;
        let max = (total - viewport).max(0.);
        let filters = row()
            .map(|v| {
                if t.classic() {
                    v.px_2().pt_2().child(self.search(cx, true))
                } else {
                    v.px_5()
                }
            })
            .pb_3()
            .gap_2()
            .flex_shrink_0()
            .child(button(t, cx, "apps", "Apps", self.p.apps, |s, _| {
                s.p.apps = !s.p.apps;
                s.save()
            }))
            .child(button(t, cx, "mine", "Mine only", self.p.mine, |s, _| {
                s.p.mine = !s.p.mine;
                s.save()
            }))
            .child(button(t, cx, "here", "This Space", self.space, |s, _| {
                s.space = !s.space;
                s.rebuild()
            }))
            .when(!t.classic(), |v| {
                v.child(grow())
                    .child(label(t, format!("{} rows", self.rows.len())))
            })
            .child(button(t, cx, "columns", "Columns…", false, |s, cx| {
                s.goto(9, cx)
            }));
        let headers = row()
            .h(px(32.))
            .flex_shrink_0()
            .bg(rgb(t.soft))
            .border_y_1()
            .border_color(rgb(t.border))
            .child(self.table_header(NAME, cx))
            .child(
                row().h_full().overflow_hidden().flex_1().child(
                    row()
                        .ml(px(-self.offset))
                        .h_full()
                        .flex_shrink_0()
                        .children(self.p.cols.iter().map(|&i| self.table_header(i, cx))),
                ),
            );
        let body = uniform_list(
            "processes",
            self.rows.len(),
            cx.processor(|s, range: std::ops::Range<usize>, _, cx| {
                range.map(|i| s.task_row(i, cx)).collect()
            }),
        )
        .track_scroll(self.scroll.clone())
        .flex_1()
        .min_h_0();
        let mut panel = col()
            .flex_1()
            .min_h_0()
            .child(filters)
            .child(headers)
            .when(self.rows.is_empty(), |d| {
                let reading = self.local.snap.tasks.is_empty();
                d.child(
                    row()
                        .p_5()
                        .gap_3()
                        .child(label(
                            t,
                            if reading {
                                "Reading processes…"
                            } else {
                                "No matching processes"
                            },
                        ))
                        .when(!reading, |v| {
                            v.child(button(
                                t,
                                cx,
                                "clear-filters",
                                "Clear filters",
                                false,
                                |s, _| s.clear_filters(),
                            ))
                        }),
                )
            })
            .child(body)
            .on_scroll_wheel(cx.listener(move |s, e: &ScrollWheelEvent, _, cx| {
                let d = e.delta.pixel_delta(px(24.));
                let x = if e.modifiers.shift && d.x == px(0.) {
                    d.y
                } else {
                    d.x
                };
                if x != px(0.) {
                    s.offset = (s.offset - f32::from(x)).clamp(0., max);
                    cx.notify()
                }
            }));
        if max > 0. {
            panel = panel.child(
                row()
                    .flex_shrink_0()
                    .ml(px(self.p.widths[NAME] as f32))
                    .h(px(14.))
                    .gap_1()
                    .child(
                        button(t, cx, "left", "‹", false, |s, _| {
                            s.offset = (s.offset - 100.).max(0.)
                        })
                        .h(px(14.)),
                    )
                    .child(
                        div()
                            .id("track")
                            .flex_1()
                            .h(px(6.))
                            .rounded_full()
                            .bg(rgb(t.border))
                            .cursor_pointer()
                            .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                                let x = f32::from(e.position().x)
                                    - SIDEBAR
                                    - s.p.widths[NAME] as f32
                                    - 36.;
                                s.offset = (x / (viewport - 72.).max(1.) * total - viewport / 2.)
                                    .clamp(0., max);
                                cx.notify()
                            }))
                            .child(
                                div()
                                    .ml(relative(self.offset / total))
                                    .w(relative(viewport / total))
                                    .h_full()
                                    .rounded_full()
                                    .bg(rgb(t.muted)),
                            ),
                    )
                    .child(
                        button(t, cx, "right", "›", false, move |s, _| {
                            s.offset = (s.offset + 100.).min(max)
                        })
                        .h(px(14.)),
                    ),
            );
        }
        let mut foot = row()
            .flex_shrink_0()
            .h(px(51.))
            .px_4()
            .gap_2()
            .border_t_1()
            .border_color(rgb(t.border));
        if let Some(a) = self.current() {
            let info = if a.group > 0 {
                format!("{} processes", a.group)
            } else {
                format!(
                    "PID {}   ·   Parent {}   ·   {} threads   ·   {}",
                    a.id.0,
                    a.parent,
                    a.text(10),
                    a.text(11)
                )
            };
            foot = foot
                .child(
                    col()
                        .flex_1()
                        .overflow_hidden()
                        .child(
                            strong(if a.title.trim().is_empty() {
                                a.name.clone()
                            } else {
                                format!("{}   ·   {}", a.name, a.title)
                            })
                            .truncate(),
                        )
                        .child(label(t, info).truncate()),
                )
                .child(button(t, cx, "switch", "Show app", false, |s, cx| {
                    s.choose(4, cx)
                }))
                .child(button(t, cx, "copy", "Copy PID", false, |s, cx| {
                    s.choose(1, cx)
                }));
            if a.editable() {
                foot = foot
                    .child(button(t, cx, "end", "End task", false, |s, cx| {
                        s.choose(2, cx)
                    }))
                    .child(
                        button(t, cx, "force", "Force quit", false, |s, cx| s.choose(3, cx))
                            .text_color(rgb(t.red)),
                    )
            } else if a.group == 0 {
                foot = foot.child(label(t, "Read only"))
            }
        } else {
            foot = foot
                .child(label(
                    t,
                    format!("{} processes", self.local.snap.tasks.len()),
                ))
                .child(grow())
                .child(label(t, "Type to search   ·   Right-click for actions"))
        }
        panel.child(foot)
    }
    fn contributors(&self, mut panel: Div, frame: &timeline::Frame) -> Div {
        let t = self.theme;
        if frame.top.is_empty() {
            panel = panel.child(label(t, "No process sample at this time."))
        }
        for (id, name, cpu) in &frame.top {
            panel = panel.child(
                row()
                    .gap_2()
                    .child(strong(name.clone()).truncate())
                    .child(label(t, format!("PID {}", id.0)))
                    .child(grow())
                    .child(percent(*cpu)),
            )
        }
        panel
    }
    fn performance(&self, cx: &mut Cx) -> Div {
        let t = self.theme;
        let i = self.page;
        let devices = &self.view().snap.devices[i];
        let mut view = col().px_5().pb_5().gap_3();
        let Some(d) = devices.get(self.device).or_else(|| devices.first()) else {
            return view.child(label(t, "No readings available."));
        };
        let mut choices = row().gap_1().flex_wrap();
        if devices.len() > 1 {
            for (j, device) in devices.iter().enumerate() {
                choices = choices.child(button(
                    t,
                    cx,
                    ("device", j),
                    device.name.clone(),
                    !self.volumes && self.device == j,
                    move |s, _| {
                        s.device = j;
                        s.volumes = false
                    },
                ))
            }
        }
        let remote = self.remote().is_some();
        if i == 4 && !remote {
            if devices.len() == 1 {
                choices = choices.child(button(
                    t,
                    cx,
                    "drive",
                    "Physical drive",
                    !self.volumes,
                    |s, _| s.volumes = false,
                ))
            }
            choices = choices.child(button(
                t,
                cx,
                "volumes",
                "Mounted filesystems",
                self.volumes,
                |s, _| s.volumes = true,
            ));
        }
        if devices.len() > 1 || (i == 4 && !remote) {
            view = view.child(choices)
        }
        if self.volumes {
            return view.children(
                self.view()
                    .snap
                    .volumes
                    .iter()
                    .map(|m| meter(t, m, t.metrics[i])),
            );
        }
        let mut header = row()
            .gap_1()
            .child(strong(d.name.clone()).text_size(px(15.)))
            .child(grow());
        for (sec, name) in [(30usize, "30s"), (60, "1m"), (300, "5m"), (900, "15m")] {
            header = header.child(button(
                t,
                cx,
                ("span", sec),
                name,
                self.p.span == sec as u64,
                move |s, _| {
                    s.view_mut().timeline.clear_cursor();
                    s.p.span = sec as u64;
                    s.save()
                },
            ));
        }
        let mut figure = row()
            .gap_3()
            .text_size(px(30.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(t.metrics[i]));
        let selected = self
            .view()
            .timeline
            .cursor
            .and_then(|at| self.view().history.get(&d.key)?.iter().find(|v| v.0 == at));
        let (primary, secondary) = match (self.view().timeline.cursor, selected) {
            (_, Some((_, a, b))) => (*a, *b),
            (Some(_), None) => (-1., -1.),
            _ => (d.primary, d.secondary),
        };
        if matches!(i, 4 | 5) {
            let names = if i == 4 {
                ["Read", "Write"]
            } else {
                ["Down", "Up"]
            };
            figure = figure
                .child(label(t, names[0]))
                .child(rate(primary))
                .child(label(t, names[1]))
                .child(
                    div()
                        .text_color(rgb(if i == 4 { t.metrics[1] } else { t.metrics[4] }))
                        .child(rate(secondary)),
                );
        } else {
            figure = figure.child(if i == 6 {
                charge(primary)
            } else {
                percent(primary)
            })
        }
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let layout = bounds.clone();
        let nearest = move |s: &Self, x: Pixels| {
            let b = bounds.get();
            let ratio = f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.);
            let age = (1. - ratio.clamp(0., 1.)) * s.p.span as f32;
            let end = s.view().snap.when?;
            let distance = |at: Instant| (end.duration_since(at).as_secs_f32() - age).abs();
            s.view()
                .timeline
                .frames
                .iter()
                .rev()
                .take_while(|f| end.duration_since(f.at).as_secs_f32() <= s.p.span as f32)
                .min_by(|a, b| distance(a.at).total_cmp(&distance(b.at)))
                .filter(|f| distance(f.at) <= s.step() * 0.6 + 0.3)
                .map(|f| f.at)
        };
        let hover = nearest.clone();
        let graph = div()
            .relative()
            .id("history")
            .h(px(180.))
            .w_full()
            .cursor_crosshair()
            .child(self.trace(self.view(), d, i, true, self.step()))
            .child(
                canvas(move |b, _, _| layout.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if s.view().timeline.cursor.is_none() || e.pressed_button == Some(MouseButton::Left)
                {
                    let at = hover(s, e.position.x);
                    if e.pressed_button == Some(MouseButton::Left) {
                        if let Some(at) = at {
                            s.inspect(at);
                            cx.notify()
                        }
                    } else if s.view().timeline.hover != at {
                        s.view_mut().timeline.hover = at;
                        cx.notify()
                    }
                }
            }))
            .on_hover(cx.listener(|s, over: &bool, _, cx| {
                if !over {
                    s.view_mut().timeline.hover = None;
                    cx.notify()
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    if let Some(at) = nearest(s, e.position.x) {
                        s.inspect(at);
                        cx.notify()
                    }
                }),
            );
        view = view.child(header).child(figure).child(graph).child(
            row()
                .justify_between()
                .child(label(t, format!("{} ago", duration(self.p.span as i64))))
                .child(label(t, if self.paused { "Pause point" } else { "Now" })),
        );
        if let Some(end) = self.view().snap.when
            && let Some(samples) = self.view().history.get(&d.key)
        {
            let mut stats = Vec::new();
            let mut scale = 1f64;
            for second in [false, true] {
                let mut sum = 0.;
                let mut count = 0;
                let mut min = f64::INFINITY;
                let mut max = 0f64;
                for &(_, a, b) in samples
                    .iter()
                    .rev()
                    .take_while(|v| end.duration_since(v.0) <= Duration::from_secs(self.p.span))
                {
                    let v = if second { b } else { a };
                    if v >= 0. {
                        count += 1;
                        sum += v;
                        min = min.min(v);
                        max = max.max(v)
                    }
                }
                if count == 0 {
                    continue;
                }
                scale = scale.max(max);
                let format = if matches!(i, 4 | 5) { rate } else { percent };
                let name = match (i, second) {
                    (4, false) => "Read",
                    (4, true) => "Write",
                    (5, false) => "Down",
                    (5, true) => "Up",
                    _ => "",
                };
                let color = if second {
                    if i == 4 { t.metrics[1] } else { t.metrics[4] }
                } else {
                    t.metrics[i]
                };
                stats.push(
                    row()
                        .gap_3()
                        .child(strong(name).text_color(rgb(color)))
                        .child(label(
                            t,
                            format!(
                                "Min  {}      Avg  {}      Peak  {}",
                                format(min),
                                format(sum / count as f64),
                                format(max)
                            ),
                        )),
                );
            }
            if !stats.is_empty() {
                let limit = if matches!(i, 4 | 5) {
                    rate(scale * 1.1)
                } else {
                    "100%".to_string()
                };
                view = view.child(
                    row()
                        .child(col().children(stats))
                        .child(grow())
                        .child(label(t, format!("Scale  0 – {limit}"))),
                );
            }
        }
        let mut controls = row().gap_2().flex_wrap();
        if i == 1 && !remote {
            controls = controls.child(button(
                t,
                cx,
                "watch",
                if let Some(end) = self
                    .local
                    .timeline
                    .until
                    .filter(|_| self.local.timeline.watching())
                {
                    format!(
                        "Stop recording · {}",
                        duration(end.saturating_duration_since(Instant::now()).as_secs() as i64)
                    )
                } else {
                    "Record 10 min".into()
                },
                self.local.timeline.watching(),
                |s, cx| {
                    if s.local.timeline.watching() {
                        s.local.timeline.until = None
                    } else {
                        s.paused = false;
                        s.view_mut().timeline.clear_cursor();
                        s.local.timeline.until = Some(Instant::now() + Duration::from_secs(600));
                        s.p.span = 900;
                    }
                    s.update_meter();
                    s.refresh(cx)
                },
            ));
        }
        if i == 1
            && let Some(end) = self.view().snap.when
            && let Some((peak, _, _)) = self
                .view()
                .history
                .get(&d.key)
                .into_iter()
                .flatten()
                .filter(|(at, v, _)| {
                    *v >= 0. && end.duration_since(*at) <= Duration::from_secs(self.p.span)
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .copied()
        {
            controls = controls.child(button(t, cx, "peak", "Inspect peak", false, move |s, _| {
                s.inspect(peak)
            }))
        }
        view = view.child(controls.child(label(
            t,
            if self.view().timeline.cursor.is_some() {
                "← → Step   ·   Space to resume"
            } else {
                if self.local.timeline.watching() {
                    "Recording while hidden · Inspecting ends recording"
                } else {
                    "Click a point to pause and inspect"
                }
            },
        )));
        if let Some(at) = self.view().timeline.cursor.or(self.view().timeline.hover)
            && let Some(frame) = self
                .view()
                .timeline
                .frames
                .iter()
                .rev()
                .find(|f| f.at == at)
        {
            let value = self
                .view()
                .history
                .get(&d.key)
                .and_then(|v| v.iter().rev().find(|v| v.0 == at))
                .map(|(_, a, b)| {
                    if matches!(i, 4 | 5) {
                        format!("{}  /  {}", rate(*a), rate(*b))
                    } else {
                        percent(*a)
                    }
                })
                .unwrap_or_else(|| "No sample".into());
            let mut panel = col()
                .gap_1()
                .p_3()
                .rounded(t.radius(10.))
                .bg(rgb(t.soft))
                .child(
                    row()
                        .gap_3()
                        .child(strong(frame.clock.clone()))
                        .child(strong(value))
                        .child(grow())
                        .child(label(
                            t,
                            if i == 1 {
                                "Top processes by CPU"
                            } else {
                                PAGES[i]
                            },
                        )),
                );
            if i == 1 {
                panel = self.contributors(panel, frame)
            }
            view = view.child(panel);
            if self.view().timeline.cursor.is_some() {
                return view;
            }
        }
        if i == 3 && d.primary < 0. {
            view = view.child(label(
                t,
                "No GPU utilization counter is available from the driver.",
            ));
        }
        view = view.children(d.meters.iter().map(|m| meter(t, m, t.metrics[i])));
        for pair in d.details.chunks(2) {
            let mut line = row().gap_5();
            for (name, value) in pair {
                line = line.child(
                    row()
                        .flex_1()
                        .py_2()
                        .border_b_1()
                        .border_color(rgb(t.border))
                        .child(label(t, name.clone()))
                        .child(grow())
                        .child(strong(value.clone())),
                )
            }
            view = view.child(line)
        }
        if i == 1 {
            view = view.child(section("Logical processors"));
            for (j, chunk) in self.view().snap.cores.chunks(4).enumerate() {
                let mut line = row().gap_3();
                for (k, &v) in chunk.iter().enumerate() {
                    line = line.child(
                        col()
                            .flex_1()
                            .gap_1()
                            .child(
                                row()
                                    .justify_between()
                                    .child(label(t, format!("CPU {}", 4 * j + k + 1)))
                                    .child(percent(v)),
                            )
                            .child(
                                div().h(px(5.)).rounded_full().bg(rgb(t.border)).child(
                                    div()
                                        .rounded_full()
                                        .h_full()
                                        .w(relative(v.max(0.) as f32 / 100.))
                                        .bg(rgb(t.metrics[i])),
                                ),
                            ),
                    )
                }
                view = view.child(line)
            }
        }
        view
    }
    fn fleet_row(&self, m: Option<&fleet::Machine>, ix: usize, cx: &mut Cx) -> Stateful<Div> {
        let t = self.theme;
        let r = m.map_or(&self.local, |m| &m.readings);
        let live = m.is_none_or(|m| m.live());
        let step = m.map_or(self.p.interval as f32, |_| fleet::STEP.as_secs_f32());
        let name = m.map_or("This Mac", |m| &m.peer.name).to_string();
        let title = if m.is_none() && !self.fleet.me.is_empty() {
            self.fleet.me.clone()
        } else {
            name
        };
        let cpu = r.snap.devices[1].first();
        let status = match m {
            Some(m) if !live => m.status(),
            _ => {
                let place = if m.is_none() { "This Mac   ·   " } else { "" };
                let busiest = r.timeline.frames.back().and_then(|f| f.top.first());
                match busiest {
                    Some((_, name, cpu)) => format!("{place}{name} {}", percent(*cpu)),
                    None => format!("{place}{}", cpu.map_or("Reading…", |d| &d.name)),
                }
            }
        };
        // A minute's average says more about spare capacity than one sample.
        let recent = cpu.and_then(|d| {
            let end = r.snap.when?;
            let values: Vec<_> = r
                .history
                .get(&d.key)?
                .iter()
                .rev()
                .take_while(|s| end.duration_since(s.0).as_secs() < 60)
                .filter(|s| s.1 >= 0.)
                .map(|s| s.1)
                .collect();
            (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
        });
        let cores = r.snap.cores.len();
        let free = match recent.filter(|_| live) {
            Some(busy) => format!("{:.1} of {cores} cores", (1. - busy / 100.) * cores as f64),
            None => DASH.into(),
        };
        let memory = r.snap.devices[2]
            .first()
            .and_then(|d| d.details.iter().find(|(k, _)| k == "Available"))
            .filter(|_| live)
            .map_or(DASH.into(), |(_, v)| format!("{v} memory"));
        let mut line = row()
            .id(("machine", ix))
            .tab_index(0)
            .focus(|v| v.border_2().border_color(rgb(t.ink)))
            .h(px(76.))
            .px_3()
            .gap_4()
            .rounded(t.radius(10.))
            .cursor_pointer()
            .hover(|v| v.bg(rgb(t.hover)))
            .active(|v| v.opacity(0.7))
            .child(
                div()
                    .size(px(8.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(rgb(if live { t.metrics[2] } else { t.muted })),
            )
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(strong(title).text_size(px(15.)).truncate())
                    .child(label(t, status).truncate()),
            );
        for i in 1..=3 {
            let mut cell = col().w(px(92.)).flex_shrink_0().gap_1();
            let reading = if live { r.snap.reading(i) } else { DASH.into() };
            cell = cell.child(strong(reading));
            if let Some(d) = r.snap.devices[i].first() {
                cell = cell.child(
                    div()
                        .h(px(26.))
                        .when(!live, |v| v.opacity(0.4))
                        .child(self.trace(r, d, i, false, step)),
                )
            }
            line = line.child(cell)
        }
        let machine = m.map(|m| m.peer.name.clone());
        line.child(
            col()
                .w(px(124.))
                .flex_shrink_0()
                .child(strong(free))
                .child(label(t, memory)),
        )
        .on_click(cx.listener(move |s, _, w, cx| {
            s.focus.focus(w);
            s.open(machine.clone(), 1, cx)
        }))
    }
    fn fleet_page(&self, cx: &mut Cx) -> Div {
        let t = self.theme;
        let (shown, others): (Vec<_>, Vec<_>) = self
            .fleet
            .machines
            .iter()
            .partition(|m| m.answered.is_some() || self.p.fleet.contains(&m.peer.name));
        let mut heads = row()
            .px_3()
            .gap_4()
            .pl(px(36.))
            .child(label(t, "Mac").flex_1());
        for (name, width) in [
            ("CPU", 92.),
            ("Memory", 92.),
            ("GPU", 92.),
            ("Spare · 1 min avg", 124.),
        ] {
            heads = heads.child(label(t, name).w(px(width)).flex_shrink_0())
        }
        let mut view = col()
            .px_5()
            .pb_5()
            .gap_2()
            .child(heads)
            .child(self.fleet_row(None, 0, cx));
        for (j, m) in shown.iter().enumerate() {
            view = view.child(self.fleet_row(Some(m), j + 1, cx))
        }
        let mut notes = col().mt_3().gap_3();
        if !self.fleet.problem.is_empty() {
            notes = notes.child(label(t, self.fleet.problem.clone()).text_color(rgb(t.red)))
        }
        if !self.p.share {
            notes = notes.child(
                row()
                    .gap_3()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(strong("Your other Macs can’t see this one"))
                            .child(label(t, SHARE_NOTE)),
                    )
                    .child(button(
                        t,
                        cx,
                        "share-now",
                        "Share This Mac",
                        true,
                        |s, _| {
                            s.p.share = true;
                            s.save()
                        },
                    )),
            )
        }
        let waiting: Vec<_> = others
            .iter()
            .filter(|m| m.peer.online)
            .map(|m| match m.state {
                fleet::State::Closed | fleet::State::Waiting => m.peer.name.clone(),
                _ => format!("{} ({})", m.peer.name, m.status().to_lowercase()),
            })
            .collect();
        if !waiting.is_empty() {
            notes = notes.child(label(
                t,
                format!(
                    "Not sharing: {}. To add a Mac, open Taskline there and turn on sharing in Settings.",
                    waiting.join(", ")
                ),
            ))
        }
        view.child(notes)
    }
    fn appearance_picker(&self, cx: &mut Cx) -> Div {
        let t = self.theme;
        let mut choices = row().gap_3().mb_2();
        for choice in Appearance::ALL {
            let selected = self.p.appearance == choice;
            let (left, right) = match choice {
                Appearance::System => (Theme::LIGHT, Theme::DARK),
                Appearance::Light => (Theme::LIGHT, Theme::LIGHT),
                Appearance::Dark => (Theme::DARK, Theme::DARK),
                Appearance::Omarchy => (Theme::OMARCHY, Theme::OMARCHY),
            };
            let mut list = col().flex_1().gap_1().pr_2();
            for width in [0.75, 0.96, 0.62, 0.85] {
                list = list.child(
                    div()
                        .h(px(4.))
                        .rounded(left.radius(2.))
                        .w(relative(width))
                        .bg(rgb(right.border)),
                );
            }
            let preview = row()
                .h(px(64.))
                .w_full()
                .gap_2()
                .rounded(left.radius(11.))
                .overflow_hidden()
                .border_2()
                .border_color(rgb(if selected { t.accent } else { t.border }))
                .bg(rgb(right.surface))
                .child(
                    col()
                        .w(relative(0.33))
                        .h_full()
                        .p_1()
                        .gap_1()
                        .bg(rgb(left.sidebar))
                        .child(
                            row().gap_1().p_1().children(
                                [0xff6159, 0xffbc30, 0x28c840]
                                    .map(|c| div().size(px(4.)).rounded_full().bg(rgb(c))),
                            ),
                        )
                        .child(
                            div()
                                .h(px(9.))
                                .rounded(left.radius(4.))
                                .bg(rgb(left.accent)),
                        ),
                )
                .child(list);
            choices = choices.child(
                col()
                    .id(choice.name())
                    .tab_index(0)
                    .focus(|v| v.border_2().border_color(rgb(t.ink)))
                    .flex_1()
                    .gap_1()
                    .items_center()
                    .cursor_pointer()
                    .hover(|v| v.opacity(0.88))
                    .active(|v| v.opacity(0.68))
                    .child(preview)
                    .child(
                        row()
                            .gap_1()
                            .when(selected, |v| {
                                v.child("✓")
                                    .text_color(rgb(t.accent))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .child(choice.name()),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.p.appearance = choice;
                        s.save();
                        cx.notify();
                    })),
            );
        }
        col()
            .gap_2()
            .pb_3()
            .mb_2()
            .border_b_1()
            .border_color(rgb(t.border))
            .child(
                row()
                    .gap_2()
                    .child(strong("Appearance"))
                    .child(label(t, "System follows your Mac.")),
            )
            .child(choices)
    }
    fn settings(&self, cx: &mut Cx) -> Div {
        let t = self.theme;
        let mut general = row().gap_1().child(strong("Refresh every")).child(grow());
        for interval in [1usize, 2, 5] {
            general = general.child(button(
                t,
                cx,
                ("interval", interval),
                format!("{interval} s"),
                self.p.interval == interval as u64,
                move |s, _| {
                    s.p.interval = interval as u64;
                    s.save()
                },
            ))
        }
        let icons = toggle(t, cx, "icons", self.p.icons, |s, _| {
            s.p.icons = !s.p.icons;
            s.save();
        });
        let shortcut = toggle(t, cx, "shortcut", self.p.shortcut, |s, _| {
            if unsafe { mac::hotkey((!s.p.shortcut) as i32) } == 0 {
                s.p.shortcut = !s.p.shortcut;
                s.message.clear();
                s.save()
            } else {
                s.message = "Shortcut unavailable. Check other apps.".into()
            }
        });
        let share = toggle(t, cx, "share", self.p.share, |s, _| {
            s.p.share = !s.p.share;
            s.save()
        });
        let defaults = button(t, cx, "defaults", "Reset columns", false, |s, _| {
            s.reset_columns()
        });
        let hint =
            "Command lines may contain secrets. GPU and network columns collect extra counters.";
        let mut view = col()
            .px_5()
            .pb_5()
            .gap_2()
            .when(t.classic(), |v| v.pt_3())
            .child(self.appearance_picker(cx))
            .child(general)
            .child(
                row()
                    .gap_1()
                    .child(strong("Menu bar"))
                    .child(grow())
                    .children(
                        ["Icon", "CPU", "Memory"]
                            .into_iter()
                            .enumerate()
                            .map(|(j, name)| {
                                button(
                                    t,
                                    cx,
                                    ("meter", j),
                                    name,
                                    self.p.meter == j,
                                    move |s, cx| {
                                        s.p.meter = j;
                                        s.save();
                                        s.refresh(cx)
                                    },
                                )
                            })
                            .collect::<Vec<_>>(),
                    ),
            )
            .child(label(
                t,
                "Live readings keep hardware sampling active while Taskline is hidden.",
            ))
            .child(
                row()
                    .justify_between()
                    .child(strong("Application icons"))
                    .child(icons),
            )
            .child(
                row()
                    .justify_between()
                    .child(strong("Global shortcut   ⇧⌘T"))
                    .child(shortcut),
            )
            .child(
                row()
                    .justify_between()
                    .child(strong("Share with my Tailscale devices"))
                    .child(share),
            )
            .child(label(
                t,
                if self.p.share {
                    fleet::status()
                } else {
                    SHARE_NOTE.into()
                },
            ))
            .child(
                row()
                    .mt_3()
                    .justify_between()
                    .child(strong("Process columns"))
                    .child(defaults),
            )
            .child(label(t, hint));
        for i in self
            .p
            .cols
            .iter()
            .copied()
            .chain((0..NAME).filter(|i| !self.p.cols.contains(i)))
        {
            let pos = self.p.cols.iter().position(|n| *n == i);
            let mut field = row()
                .gap_1()
                .h(px(35.))
                .child(
                    button(
                        t,
                        cx,
                        ("show", i),
                        if pos.is_some() { "✓" } else { "＋" },
                        pos.is_some(),
                        move |s, _| s.toggle_column(i),
                    )
                    .w(px(34.)),
                )
                .child(div().ml_2().child(FIELDS[i]))
                .child(grow());
            if let Some(j) = pos {
                field = field
                    .child(button(t, cx, ("prev", i), "↑", false, move |s, _| {
                        if j > 0 {
                            s.p.cols.swap(j, j - 1);
                            s.save()
                        }
                    }))
                    .child(button(t, cx, ("next", i), "↓", false, move |s, _| {
                        if j + 1 < s.p.cols.len() {
                            s.p.cols.swap(j, j + 1);
                            s.save()
                        }
                    }))
                    .child(button(t, cx, ("narrow", i), "−", false, move |s, _| {
                        s.p.widths[i] = (s.p.widths[i] - 12).max(64);
                        s.save()
                    }))
                    .child(
                        label(t, format!("{} px", self.p.widths[i]))
                            .w(px(55.))
                            .text_center(),
                    )
                    .child(button(t, cx, ("wide", i), "+", false, move |s, _| {
                        s.p.widths[i] = (s.p.widths[i] + 12).min(if i == 6 { 1600 } else { 480 });
                        s.save()
                    }))
            }
            view = view.child(field)
        }
        view.child(label(
            t,
            concat!(
                "Taskline for Mac ",
                env!("CARGO_PKG_VERSION"),
                "   ·   Based on omarchy-taskline by Foxems   ·   MIT"
            ),
        ))
    }
    fn management(&self, cx: &mut Cx) -> Div {
        let t = self.theme;
        let startup = self.page == 7;
        let mut top = row().gap_2();
        if startup {
            top = top.child(button(
                t,
                cx,
                "login",
                "Open Login Items ↗",
                false,
                |_, cx| {
                    cx.open_url("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")
                },
            ))
        } else {
            for (system, name) in [(false, "User"), (true, "System")] {
                top = top.child(button(
                    t,
                    cx,
                    name,
                    name,
                    self.system == system,
                    move |s, cx| {
                        s.system = system;
                        s.load(None, cx)
                    },
                ))
            }
        }
        top = top.child(button(
            t,
            cx,
            "filter",
            if startup { "Apps only" } else { "Failed only" },
            self.filtered,
            |s, _| s.filtered = !s.filtered,
        ));
        let q = self.query.to_lowercase();
        let indices: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                (!self.filtered
                    || if startup {
                        a.source == manage::Source::Login
                    } else {
                        a.failed
                    })
                    && (q.is_empty()
                        || a.name.to_lowercase().contains(&q)
                        || a.path.to_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect();
        let count = indices.len();
        let note = if startup {
            "Changes apply at next sign-in. Manage app-owned background items in System Settings."
        } else {
            "Only your own LaunchAgents can be changed. KeepAlive jobs may restart automatically."
        };
        let render = cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
            range
                .map(|i| {
                    let a = &s.items[indices[i]];
                    let title = col()
                        .flex_1()
                        .overflow_hidden()
                        .child(strong(a.name.clone()).truncate())
                        .child(label(t, a.path.clone()).truncate());
                    let state =
                        label(t, a.status.clone()).when(a.failed, |d| d.text_color(rgb(t.red)));
                    let mut line = row()
                        .w_full()
                        .h(px(55.))
                        .gap_3()
                        .border_b_1()
                        .border_color(rgb(t.border))
                        .child(title)
                        .child(state);
                    for action in a.actions(startup) {
                        let item = a.clone();
                        line = line.child(button(t, cx, (action, i), action, false, move |s, _| {
                            s.ask(Confirm::Change(item.clone(), action))
                        }))
                    }
                    line
                })
                .collect()
        });
        col()
            .flex_1()
            .min_h_0()
            .px_5()
            .gap_3()
            .child(top)
            .child(label(t, note))
            .when(count == 0, |v| {
                let filtered = self.filtered || !q.is_empty();
                v.child(
                    row()
                        .gap_3()
                        .child(label(
                            t,
                            if self.loading {
                                "Reading launchd…"
                            } else if !startup && self.filtered && q.is_empty() {
                                "No failed services"
                            } else {
                                "No matching items"
                            },
                        ))
                        .when(!self.loading && filtered, |v| {
                            v.child(button(
                                t,
                                cx,
                                "clear-filters",
                                "Clear filters",
                                false,
                                |s, _| s.clear_filters(),
                            ))
                        }),
                )
            })
            .child(
                uniform_list("services", count, render)
                    .track_scroll(self.scroll.clone())
                    .flex_1()
                    .min_h_0(),
            )
    }
    fn overlay(&self, cx: &mut Cx) -> Stateful<Div> {
        let t = self.theme;
        let mut panel = col()
            .w(px(390.))
            .gap_3()
            .p_5()
            .rounded(t.radius(18.))
            .shadow_lg()
            .bg(rgb(t.surface));
        if let Some(confirm) = &self.confirm {
            let (action, body) = match confirm {
                Confirm::Signal(a, force) => (
                    if *force { "Force quit" } else { "End task" },
                    format!(
                        "{} (PID {}) may lose unsaved work. Only this process will receive {}.",
                        a.name,
                        a.id.0,
                        if *force { "SIGKILL" } else { "SIGTERM" }
                    ),
                ),
                Confirm::Change(a, verb) => (
                    *verb,
                    format!(
                        "{}\n{}\n{}",
                        a.name,
                        a.path,
                        if self.page == 7 {
                            "This changes the next sign-in."
                        } else {
                            "This can interrupt running apps immediately."
                        }
                    ),
                ),
                Confirm::Reset => (
                    "Reset settings",
                    "Restore the default appearance, columns, sampling interval, filters and shortcut, and stop sharing this Mac?".into(),
                ),
            };
            panel = panel
                .child(strong(format!("{action}?")).text_size(px(18.)))
                .child(body)
                .child(
                    row()
                        .gap_2()
                        .justify_end()
                        .child(
                            button(t, cx, "cancel", "Cancel", false, |s, _| s.confirm = None)
                                .border_2()
                                .border_color(rgb(if self.accept { t.surface } else { t.ink })),
                        )
                        .child(
                            button(t, cx, "confirm", action, true, |s, cx| s.confirm(cx))
                                .bg(rgb(t.red))
                                .border_2()
                                .border_color(rgb(if self.accept { t.ink } else { t.surface })),
                        ),
                );
        } else if let Some(current) = self.chooser {
            panel = panel.child(strong("Process columns"));
            for pair in (0..=NAME).collect::<Vec<_>>().chunks(2) {
                panel =
                    panel.child(row().gap_2().children(pair.iter().map(|&i| {
                        let shown = self.p.cols.contains(&i);
                        let name = if i == NAME {
                            "Reset columns".into()
                        } else {
                            format!("{}  {}", if shown { "✓" } else { "＋" }, FIELDS[i])
                        };
                        button(t, cx, ("choose", i), name, false, move |s, _| {
                            s.choose_column(i)
                        })
                        .flex_1()
                        .border_2()
                        .border_color(rgb(if i == current { t.accent } else { t.surface }))
                    })));
            }
        } else if let Some(a) = self.current() {
            panel = panel.child(strong(format!("{}   ·   {}", a.name, a.id.0)));
            for i in self.action_ids() {
                let name = match i {
                    0 if a.group > 0 => {
                        if self.expanded.contains(&a.id) {
                            "Collapse"
                        } else {
                            "Expand"
                        }
                    }
                    1 => "Copy PID",
                    2 => "End task…",
                    3 => "Force quit…",
                    5 => "Columns…",
                    _ => "Show app",
                };
                panel = panel.child(button(
                    t,
                    cx,
                    ("action", i),
                    name,
                    self.menu == Some(i),
                    move |s, cx| s.choose(i, cx),
                ));
            }
        }
        row()
            .id("overlay")
            .absolute()
            .inset_0()
            .justify_center()
            .bg(rgba(0x08141050))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.menu = None;
                    s.chooser = None;
                    s.confirm = None;
                    cx.notify()
                }),
            )
            .child(
                panel
                    .id("modal")
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            )
    }
}
impl Render for Taskline {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        if self.confirm.is_some()
            || self.chooser.is_some()
            || self.menu.is_some()
            || w.focused(cx).is_none()
        {
            self.focus.focus(w)
        }
        let t = self.theme;
        let max = (self.p.cols.iter().map(|i| self.p.widths[*i]).sum::<u32>() as f32
            - self.table_width(w))
        .max(0.);
        self.offset = self.offset.min(max);
        let mut content = col()
            .bg(rgb(t.surface))
            .h_full()
            .flex_1()
            .min_w_0()
            .child(self.toolbar(cx));
        if !self.message.is_empty() {
            content = content.child(
                row()
                    .mx_4()
                    .mb_2()
                    .px_2()
                    .bg(rgb(t.soft))
                    .child(label(t, self.message.clone()).flex_1().truncate())
                    .child(button(t, cx, "dismiss", "×", false, |s, _| {
                        s.message.clear()
                    })),
            )
        }
        content = match self.page {
            0 if self.replaying() => {
                let frame = self.view().timeline.frames.iter().rev().find(|f| {
                    let cursor = self.view().timeline.cursor;
                    cursor.is_none() || Some(f.at) == cursor
                });
                let hint = if self.remote().is_some() {
                    "The five busiest processes   ·   ← → Step through history   ·   Open Taskline on that Mac to manage them"
                } else {
                    "Read-only sample   ·   ← → Step through history   ·   Resume for all processes"
                };
                let mut panel = col().px_5().gap_3();
                if let Some(frame) = frame {
                    panel = self.contributors(
                        panel.child(strong(format!(
                            "{}   ·   Top processes by CPU",
                            frame.clock
                        ))),
                        frame,
                    )
                }
                content.child(panel.child(label(t, hint)))
            }
            0 => content.child(self.processes(w, cx)),
            7 | 8 => content.child(self.management(cx)),
            _ => content.child(
                div()
                    .id(("body", self.page))
                    .flex_1()
                    .overflow_y_scroll()
                    .child(if self.page == 9 {
                        self.settings(cx)
                    } else if self.page == FLEET {
                        self.fleet_page(cx)
                    } else {
                        self.performance(cx)
                    }),
            ),
        };
        row()
            .relative()
            .size_full()
            .when(t.classic(), |v| {
                v.font_family("Menlo")
                    .border_1()
                    .border_color(rgb(t.accent))
            })
            .text_color(rgb(t.ink))
            .text_size(px(if t.classic() { 12. } else { 13. }))
            .line_height(px(18.))
            .tab_group()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::drag_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| {
                    if s.drag.take().is_some() && s.moved {
                        s.save()
                    }
                }),
            )
            .child(self.nav(cx))
            .child(content)
            .when(
                self.confirm.is_some() || self.chooser.is_some() || self.menu.is_some(),
                |e| e.child(self.overlay(cx)),
            )
    }
}
