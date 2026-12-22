use super::*;
const INK: u32 = 0x202927;
const MUTED: u32 = 0x63716e;
const GREEN: u32 = 0x087760;
const BORDER: u32 = 0xe2e8e6;
const WHITE: u32 = 0xffffff;
const TINT: u32 = 0xe0f1ea;
const SOFT: u32 = 0xf3f6f5;
const RED: u32 = 0xc53d35;
const COLORS: [u32; 7] = [
    GREEN, 0x149573, 0x487ad7, 0x9360c1, 0xc77a22, 0x138ba7, 0x609c25,
];
use std::time::Instant;
type Cx<'a> = Context<'a, Taskline>;
fn row() -> Div {
    div().flex().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn label(s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(MUTED))
        .child(s.into())
}
fn strong(s: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(s.into())
}
fn grow() -> Div {
    div().flex_1()
}
fn button(
    cx: &mut Cx,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    active: bool,
    click: impl Fn(&mut Taskline, &mut Cx) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .flex_shrink_0()
        .h(px(28.))
        .px_3()
        .rounded(px(7.))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .bg(rgb(if active { GREEN } else { SOFT }))
        .text_color(rgb(if active { WHITE } else { INK }))
        .cursor_pointer()
        .hover(move |d| d.bg(rgb(if active { 0x055d4b } else { 0xe5ece9 })))
        .child(text.into())
        .on_click(cx.listener(move |s, _, _, cx| {
            click(s, cx);
            cx.notify()
        }))
}
fn section(s: &'static str) -> Div {
    strong(s).mt_4().mb_2().text_size(px(14.))
}
fn chart(samples: Vec<(f32, f32, f32)>, color: u32, big: bool) -> impl IntoElement {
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
                        rgb(BORDER),
                    ));
                }
            }
            for second in [false, true] {
                let points: Vec<_> = samples
                    .iter()
                    .filter_map(|&(x, y, z)| {
                        let v = if second { z } else { y };
                        (v >= 0.).then(|| at(x, v.clamp(0., 1.)))
                    })
                    .collect();
                if points.len() < 2 {
                    continue;
                }
                let tint = if second {
                    if color == COLORS[4] {
                        0x487ad7
                    } else {
                        0xde8542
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
        },
    )
    .size_full()
}
impl Taskline {
    fn trace(&self, d: &Device, i: usize, big: bool) -> impl IntoElement {
        let span = if big { self.p.span } else { 60 } as f32;
        let t = self.snap.when.unwrap_or_else(Instant::now);
        let points: Vec<_> = self
            .history
            .get(&d.key)
            .into_iter()
            .flatten()
            .filter_map(|(at, a, b)| {
                let x = 1. - t.duration_since(*at).as_secs_f32() / span;
                (x >= 0.).then_some((x, *a as f32, *b as f32))
            })
            .collect();
        let max = if matches!(i, 4 | 5) {
            points.iter().fold(1f32, |m, (_, a, b)| m.max(*a).max(*b)) * 1.1
        } else {
            100.
        };
        chart(
            points
                .into_iter()
                .map(|(x, a, b)| (x, a / max, b / max))
                .collect(),
            COLORS[i],
            big,
        )
    }
    fn nav(&self, cx: &mut Cx) -> Div {
        let mut nav = col()
            .w(px(212.))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(0xf2f6f4))
            .border_r_1()
            .border_color(rgb(BORDER))
            .px_3()
            .pb_3()
            .gap_1()
            .child(
                row()
                    .h(px(56.))
                    .flex_shrink_0()
                    .justify_end()
                    .pr_2()
                    .child(strong("Taskline").text_size(px(15.)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            );
        for (i, &name) in PAGES.iter().enumerate() {
            let metric = (1..=6).contains(&i);
            if i == 6 && self.snap.when.is_some() && self.snap.devices[i].is_empty() {
                continue;
            }
            if i == 1 || i == 7 {
                nav = nav.child(div().mx_2().my_1().h(px(1.)).bg(rgb(BORDER)))
            }
            if i == 9 {
                nav = nav.child(grow())
            }
            let mut b = row()
                .id(("nav", i))
                .px_3()
                .flex_shrink_0()
                .h(px(if metric { 48. } else { 35. }))
                .rounded(px(8.))
                .gap_2()
                .when(i == self.page, |e| {
                    e.bg(rgb(0xd9e8e1)).text_color(rgb(0x095b47))
                })
                .cursor_pointer()
                .hover(|d| d.bg(rgb(0xe2ebe6)))
                .on_click(cx.listener(move |s, _, _, cx| s.goto(i, cx)));
            if metric {
                b = b.child(
                    col()
                        .flex_1()
                        .child(strong(name))
                        .child(label(self.snap.reading(i))),
                );
                if let Some(device) = self.snap.devices[i].first() {
                    b = b.child(
                        div()
                            .w(px(68.))
                            .h(px(26.))
                            .child(self.trace(device, i, false)),
                    )
                }
            } else {
                b = b
                    .child(div().w(px(19.)).text_size(px(17.)).child(match i {
                        0 => "☷",
                        7 => "↗",
                        8 => "⇄",
                        _ => "⚙",
                    }))
                    .child(strong(name))
            }
            nav = nav.child(b)
        }
        nav
    }
    fn toolbar(&self, cx: &mut Cx) -> Div {
        let mut bar = row().flex_shrink_0().h(px(62.)).px_5().gap_2().child(
            row()
                .flex_1()
                .h_full()
                .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                .child(strong(PAGES[self.page]).text_size(px(21.))),
        );
        if matches!(self.page, 0 | 7 | 8) {
            bar = bar.child(
                row()
                    .id("search")
                    .h(px(29.))
                    .w(px(216.))
                    .px_2()
                    .rounded(px(7.))
                    .gap_2()
                    .border_1()
                    .border_color(rgb(if self.searching { GREEN } else { BORDER }))
                    .cursor(CursorStyle::IBeam)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.searching = true;
                        cx.notify()
                    }))
                    .child(label("⌕").text_size(px(18.)))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_color(rgb(if self.query.is_empty() { MUTED } else { INK }))
                            .child(if self.query.is_empty() {
                                if self.searching {
                                    "│".into()
                                } else {
                                    "Search   ⌘F".into()
                                }
                            } else {
                                self.query.clone()
                            }),
                    )
                    .when(!self.query.is_empty(), |d| {
                        d.child(button(cx, "clear", "×", false, |s, cx| {
                            cx.stop_propagation();
                            s.query.clear();
                            s.searching = false;
                            s.rebuild()
                        }))
                    }),
            );
        }
        if self.page <= 6 {
            bar = bar.child(button(
                cx,
                "pause",
                if self.paused { "Resume" } else { "Pause" },
                self.paused,
                |s, cx| s.pause(cx),
            ))
        }
        if matches!(self.page, 7 | 8) {
            bar = bar.child(button(cx, "refresh", "Refresh", false, |s, cx| {
                s.load(None, cx)
            }))
        }
        if self.page == 9 {
            bar = bar.child(button(cx, "reset", "Reset settings", false, |s, _| {
                s.confirm = Some(Confirm::Reset)
            }))
        }
        bar
    }
    fn table_header(&self, i: usize, cx: &mut Cx) -> Stateful<Div> {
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
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .pl_2()
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(if self.p.sort == i { GREEN } else { MUTED }))
            .cursor_pointer()
            .hover(|e| e.bg(rgb(0xe5eeea)))
            .on_mouse_down(MouseButton::Right, cx.listener(|s, _, _, cx| s.goto(9, cx)))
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
                        !matches!(i, NAME | 5 | 6 | 9)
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
                    .child(format!("{}{arrow}", FIELDS[i])),
            )
            .child(
                div()
                    .id(("resize", i))
                    .w(px(8.))
                    .h(px(17.))
                    .border_r_1()
                    .border_color(rgb(0xd4deda))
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
                label(if !group {
                    ""
                } else if self.expanded.contains(&id) {
                    "⌄"
                } else {
                    "›"
                })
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
            name = name.child(label(a.group.to_string()))
        }
        let mut fields = row().overflow_hidden().flex_1();
        let mut inner = row().ml(px(-self.offset)).flex_shrink_0();
        for &i in &self.p.cols {
            inner = inner.child(
                div()
                    .w(px(self.p.widths[i] as f32))
                    .px_2()
                    .truncate()
                    .when(i == 0 && a.values[0] >= 5., |d| {
                        d.text_color(rgb(GREEN)).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(a.text(i)),
            )
        }
        fields = fields.child(inner);
        row()
            .id(("task", ix))
            .h(px(36.))
            .w_full()
            .bg(rgb(if selected {
                TINT
            } else if ix % 2 == 1 {
                0xf8faf9
            } else {
                WHITE
            }))
            .when(!selected, |d| d.hover(|d| d.bg(rgb(0xeff4f2))))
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
    fn processes(&self, w: &Window, cx: &mut Cx) -> Div {
        let viewport = f32::from(w.viewport_size().width) - 212. - self.p.widths[NAME] as f32;
        let total = self.p.cols.iter().map(|i| self.p.widths[*i]).sum::<u32>() as f32;
        let max = (total - viewport).max(0.);
        let filters = row()
            .px_5()
            .pb_3()
            .gap_2()
            .flex_shrink_0()
            .child(button(cx, "apps", "Apps", self.p.apps, |s, _| {
                s.p.apps = !s.p.apps;
                s.save()
            }))
            .child(button(cx, "mine", "Mine only", self.p.mine, |s, _| {
                s.p.mine = !s.p.mine;
                s.save()
            }))
            .child(button(cx, "here", "This Space", self.space, |s, _| {
                s.space = !s.space;
                s.rebuild()
            }))
            .child(grow())
            .child(label(format!("{} rows", self.rows.len())))
            .child(button(cx, "columns", "Columns…", false, |s, cx| {
                s.goto(9, cx)
            }));
        let headers = row()
            .h(px(32.))
            .flex_shrink_0()
            .bg(rgb(SOFT))
            .border_y_1()
            .border_color(rgb(BORDER))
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
                d.child(
                    label(if self.snap.when.is_none() {
                        "Reading processes…"
                    } else {
                        "No matching processes"
                    })
                    .p_5(),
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
                        button(cx, "left", "‹", false, |s, _| {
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
                            .bg(rgb(BORDER))
                            .cursor_pointer()
                            .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                                let x = f32::from(e.position().x)
                                    - 212.
                                    - s.p.widths[NAME] as f32
                                    - 36.;
                                s.offset =
                                    (x / (viewport - 72.) * total - viewport / 2.).clamp(0., max);
                                cx.notify()
                            }))
                            .child(
                                div()
                                    .ml(relative(self.offset / total))
                                    .w(relative(viewport / total))
                                    .h_full()
                                    .rounded_full()
                                    .bg(rgb(MUTED)),
                            ),
                    )
                    .child(
                        button(cx, "right", "›", false, move |s, _| {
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
            .border_color(rgb(BORDER));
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
                        .child(strong(a.name.clone()).truncate())
                        .child(label(info).truncate()),
                )
                .child(button(cx, "switch", "Show app", false, |s, cx| {
                    s.choose(4, cx)
                }))
                .child(button(cx, "copy", "Copy PID", false, |s, cx| {
                    s.choose(1, cx)
                }));
            if a.editable() {
                foot = foot
                    .child(button(cx, "end", "End task", false, |s, cx| {
                        s.choose(2, cx)
                    }))
                    .child(
                        button(cx, "force", "Force quit", false, |s, cx| s.choose(3, cx))
                            .text_color(rgb(RED)),
                    )
            }
        } else {
            foot = foot
                .child(label(format!("{} processes", self.snap.tasks.len())))
                .child(grow())
                .child(label("Type to search   ·   Right-click for actions"))
        }
        panel.child(foot)
    }
    fn performance(&self, cx: &mut Cx) -> Div {
        let i = self.page;
        let devices = &self.snap.devices[i];
        let mut view = col().px_5().pb_5().gap_3();
        let Some(d) = devices.get(self.device).or_else(|| devices.first()) else {
            return view.child(label("No readings available."));
        };
        let mut choices = row().gap_1().flex_wrap();
        if devices.len() > 1 {
            for (j, device) in devices.iter().enumerate() {
                choices = choices.child(button(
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
        if i == 4 {
            if devices.len() == 1 {
                choices = choices.child(button(
                    cx,
                    "drive",
                    "Physical drive",
                    !self.volumes,
                    |s, _| s.volumes = false,
                ))
            }
            choices = choices.child(button(
                cx,
                "volumes",
                "Mounted filesystems",
                self.volumes,
                |s, _| s.volumes = true,
            ));
        }
        if devices.len() > 1 || i == 4 {
            view = view.child(choices)
        }
        if self.volumes {
            for (name, value) in &self.snap.volumes {
                view = view.child(
                    row()
                        .py_3()
                        .border_b_1()
                        .border_color(rgb(BORDER))
                        .child(strong(name.clone()))
                        .child(grow())
                        .child(label(value.clone())),
                )
            }
            return view;
        }
        let mut header = row()
            .gap_1()
            .child(strong(d.name.clone()).text_size(px(15.)))
            .child(grow());
        for (sec, name) in [(30usize, "30s"), (60, "1m"), (300, "5m"), (900, "15m")] {
            header = header.child(button(
                cx,
                ("span", sec),
                name,
                self.p.span == sec as u64,
                move |s, _| {
                    s.p.span = sec as u64;
                    s.save()
                },
            ));
        }
        let mut figure = row()
            .gap_3()
            .text_size(px(30.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(COLORS[i]));
        if matches!(i, 4 | 5) {
            let names = if i == 4 {
                ["Read", "Write"]
            } else {
                ["Down", "Up"]
            };
            figure = figure
                .child(label(names[0]))
                .child(rate(d.primary))
                .child(label(names[1]))
                .child(
                    div()
                        .text_color(rgb(if i == 4 { 0x487ad7 } else { 0xde8542 }))
                        .child(rate(d.secondary)),
                );
        } else {
            figure = figure.child(percent(d.primary))
        }
        view = view
            .child(header)
            .child(figure)
            .child(div().h(px(180.)).w_full().child(self.trace(d, i, true)))
            .child(
                row()
                    .justify_between()
                    .child(label(format!("{} ago", duration(self.p.span as i64))))
                    .child(label(if self.paused { "Paused" } else { "Now" })),
            );
        for pair in d.details.chunks(2) {
            let mut line = row().gap_5();
            for (name, value) in pair {
                line = line.child(
                    row()
                        .flex_1()
                        .py_2()
                        .border_b_1()
                        .border_color(rgb(BORDER))
                        .child(label(name.clone()))
                        .child(grow())
                        .child(strong(value.clone())),
                )
            }
            view = view.child(line)
        }
        if i == 1 {
            view = view.child(section("Logical processors"));
            for (j, chunk) in self.snap.cores.chunks(4).enumerate() {
                let mut line = row().gap_3();
                for (k, &v) in chunk.iter().enumerate() {
                    line = line.child(
                        col()
                            .flex_1()
                            .gap_1()
                            .child(
                                row()
                                    .justify_between()
                                    .child(label(format!("CPU {}", 4 * j + k + 1)))
                                    .child(percent(v)),
                            )
                            .child(
                                div().h(px(5.)).rounded_full().bg(rgb(BORDER)).child(
                                    div()
                                        .rounded_full()
                                        .h_full()
                                        .w(relative(v.max(0.) as f32 / 100.))
                                        .bg(rgb(COLORS[i])),
                                ),
                            ),
                    )
                }
                view = view.child(line)
            }
        }
        view
    }
    fn settings(&self, cx: &mut Cx) -> Div {
        let mut general = row().gap_1().child(strong("Refresh every")).child(grow());
        for interval in [1usize, 2, 5] {
            general = general.child(button(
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
        let icons = button(
            cx,
            "icons",
            if self.p.icons { "On" } else { "Off" },
            self.p.icons,
            |s, _| {
                s.p.icons = !s.p.icons;
                s.save();
            },
        );
        let shortcut = button(
            cx,
            "shortcut",
            if self.p.shortcut { "On" } else { "Off" },
            self.p.shortcut,
            |s, _| {
                if unsafe { mac::hotkey((!s.p.shortcut) as i32) } == 0 {
                    s.p.shortcut = !s.p.shortcut;
                    s.message.clear();
                    s.save()
                } else {
                    s.message = "Shortcut unavailable. Check other apps.".into()
                }
            },
        );
        let defaults = button(cx, "defaults", "Reset columns", false, |s, _| {
            let p = Prefs::default();
            s.p.cols = p.cols;
            s.p.widths = p.widths;
            s.p.sort = 0;
            s.p.desc = true;
            s.offset = 0.;
            s.save()
        });
        let hint =
            "Command lines may contain secrets. GPU and network columns collect extra counters.";
        let mut view = col()
            .px_5()
            .pb_5()
            .gap_2()
            .child(general)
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
                    .mt_3()
                    .justify_between()
                    .child(strong("Process columns"))
                    .child(defaults),
            )
            .child(label(hint));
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
                        cx,
                        ("show", i),
                        if pos.is_some() { "✓" } else { "＋" },
                        pos.is_some(),
                        move |s, _| {
                            if let Some(j) = pos {
                                s.p.cols.remove(j);
                                if s.p.sort == i {
                                    s.p.sort = NAME;
                                    s.p.desc = false
                                }
                            } else {
                                s.p.cols.push(i)
                            }
                            s.offset = 0.;
                            s.save()
                        },
                    )
                    .w(px(34.)),
                )
                .child(div().ml_2().child(FIELDS[i]))
                .child(grow());
            if let Some(j) = pos {
                field = field
                    .child(button(cx, ("prev", i), "↑", false, move |s, _| {
                        if j > 0 {
                            s.p.cols.swap(j, j - 1);
                            s.save()
                        }
                    }))
                    .child(button(cx, ("next", i), "↓", false, move |s, _| {
                        if j + 1 < s.p.cols.len() {
                            s.p.cols.swap(j, j + 1);
                            s.save()
                        }
                    }))
                    .child(button(cx, ("narrow", i), "−", false, move |s, _| {
                        s.p.widths[i] = (s.p.widths[i] - 12).max(64);
                        s.save()
                    }))
                    .child(
                        label(format!("{} px", self.p.widths[i]))
                            .w(px(55.))
                            .text_center(),
                    )
                    .child(button(cx, ("wide", i), "+", false, move |s, _| {
                        s.p.widths[i] = (s.p.widths[i] + 12).min(if i == 6 { 1600 } else { 480 });
                        s.save()
                    }))
            }
            view = view.child(field)
        }
        view.child(label(
            "Taskline for Mac   ·   Based on omarchy-taskline by Foxems   ·   MIT",
        ))
    }
    fn management(&self, cx: &mut Cx) -> Div {
        let startup = self.page == 7;
        let mut top = row().gap_2();
        if startup {
            top = top.child(button(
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
                        .child(label(a.path.clone()).truncate());
                    let state = label(a.status.clone()).when(a.failed, |d| d.text_color(rgb(RED)));
                    let mut line = row()
                        .w_full()
                        .h(px(55.))
                        .gap_3()
                        .border_b_1()
                        .border_color(rgb(BORDER))
                        .child(title)
                        .child(state);
                    for action in a.actions(startup) {
                        let item = a.clone();
                        line = line.child(button(cx, (action, i), action, false, move |s, _| {
                            s.confirm = Some(Confirm::Change(item.clone(), action))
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
            .child(label(note))
            .when(count == 0, |v| {
                v.child(label(if self.loading {
                    "Reading launchd…"
                } else {
                    "No matching items"
                }))
            })
            .child(
                uniform_list("services", count, render)
                    .track_scroll(self.scroll.clone())
                    .flex_1()
                    .min_h_0(),
            )
    }
    fn overlay(&self, cx: &mut Cx) -> Stateful<Div> {
        let mut panel = col()
            .w(px(390.))
            .gap_3()
            .p_5()
            .rounded_xl()
            .shadow_lg()
            .bg(rgb(WHITE));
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
                    "Restore the default columns, sampling interval, filters and shortcut?".into(),
                ),
            };
            panel = panel
                .child(strong(format!("{action}?")).text_size(px(18.)))
                .child(body)
                .child(
                    row()
                        .gap_2()
                        .justify_end()
                        .child(button(cx, "cancel", "Cancel", false, |s, _| {
                            s.confirm = None
                        }))
                        .child(
                            button(cx, "confirm", action, true, |s, cx| s.confirm(cx)).bg(rgb(RED)),
                        ),
                );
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
                    _ => "Show app",
                };
                panel = panel.child(button(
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
        let max = (self.p.cols.iter().map(|i| self.p.widths[*i]).sum::<u32>() as f32
            + 212.
            + self.p.widths[NAME] as f32
            - f32::from(w.viewport_size().width))
        .max(0.);
        self.offset = self.offset.min(max);
        let mut content = col().h_full().flex_1().min_w_0().child(self.toolbar(cx));
        if !self.message.is_empty() {
            content = content.child(
                row()
                    .mx_4()
                    .mb_2()
                    .px_2()
                    .bg(rgb(SOFT))
                    .child(label(self.message.clone()).flex_1().truncate())
                    .child(button(cx, "dismiss", "×", false, |s, _| s.message.clear())),
            )
        }
        content = match self.page {
            0 => content.child(self.processes(w, cx)),
            7 | 8 => content.child(self.management(cx)),
            _ => content.child(
                div()
                    .id(("body", self.page))
                    .flex_1()
                    .overflow_y_scroll()
                    .child(if self.page == 9 {
                        self.settings(cx)
                    } else {
                        self.performance(cx)
                    }),
            ),
        };
        row()
            .relative()
            .size_full()
            .bg(rgb(WHITE))
            .text_color(rgb(INK))
            .text_size(px(13.))
            .line_height(px(18.))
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
            .when(self.confirm.is_some() || self.menu.is_some(), |e| {
                e.child(self.overlay(cx))
            })
    }
}
