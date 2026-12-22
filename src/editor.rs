use crate::{draw::*, model, spatial};
mod placement;
use klone::craft::{Craft, PARTS, Part, Report, Source};
use placement::{Candidate, Tools};
use std::collections::VecDeque;
use std::{fs, io, path::PathBuf};

const LEFT: f32 = 214.;
const RIGHT: f32 = 218.;
const TOP: f32 = 64.;
const FOOT: f32 = 44.;
const STEEL: Color = 0xa6b3beff;
const AMBER: Color = 0xffb440ff;
const MINT: Color = 0x9df4adff;
const BLACK: Color = 0x0c1116ff;

fn stripes(g: &mut Canvas, x: f32, y: f32, n: usize) {
    for i in 0..n {
        let x = x + i as f32 * 10.;
        g.quad(
            [(x + 4., y), (x + 10., y), (x + 6., y + 8.), (x, y + 8.)],
            [AMBER; 4],
        );
    }
}
fn switch(g: &mut Canvas, r: Rect, enabled: bool) -> Color {
    let hot = enabled && g.over(r);
    bevel(g, r, 6., BLACK, 0x121a22ff);
    bevel(
        g,
        r.inset(1.),
        5.,
        if hot { AMBER } else { STEEL },
        if hot { 0xc9811eff } else { 0x252f38ff },
    );
    let (a, b) = if hot {
        (0x677886ff, 0x455667ff)
    } else {
        (0x55636fff, 0x2c3844ff)
    };
    bevel(g, r.inset(2.), 4., a, b);
    if hot {
        AMBER
    } else if enabled {
        WHITE
    } else {
        DIM
    }
}
// A fixed-width, five-place, seven-segment LCD. Decimal points sit between
// columns. The inactive electrodes remain visible under the glass.
fn digits(g: &mut Canvas, end: f32, y: f32, value: f64, precision: u32, c: Color) {
    const MASK: [u8; 10] = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111];
    const LINES: [(f32, f32, f32, f32); 7] = [
        (1., 0., 8., 0.),
        (9., 1., 9., 7.),
        (9., 9., 9., 15.),
        (1., 16., 8., 16.),
        (0., 9., 0., 15.),
        (0., 1., 0., 7.),
        (1., 8., 8., 8.),
    ];
    let mut v = (value * 10f64.powi(precision as i32))
        .round()
        .clamp(0., 99999.) as u32;
    for place in 0..5 {
        let x = end
            - 10.
            - 14. * place as f32
            - if precision > 0 && place >= precision {
                3.
            } else {
                0.
            };
        let mask = if v > 0 || place <= precision {
            MASK[(v % 10) as usize]
        } else {
            0
        };
        for (i, (x0, y0, x1, y1)) in LINES.iter().copied().enumerate() {
            let color = if mask & (1 << i) != 0 { c } else { 0x243737ff };
            g.line((x + x0, y + y0), (x + x1, y + y1), 2.1, color);
        }
        if precision > 0 && place == precision {
            g.circle(x + 13., y + 15.5, 1.35, c);
        }
        v /= 10;
    }
}

fn part_label(p: Part) -> &'static str {
    match p {
        Part::Capsule => "Aster",
        Part::Tank => "T-22",
        Part::Gear => "Gear",
        Part::Engine => "Pico",
        Part::Split => "Stack dec.",
        Part::Adapter => "Adaptor",
        Part::Radial => "Radial dec.",
        Part::Core => "T-145",
        Part::Booster => "Booster",
        Part::Main => "Atlas",
    }
}

fn control(g: &Canvas) -> bool {
    if g.i.released {
        g.i.release_control
    } else {
        g.i.keys[crate::platform::CONTROL] != 0
    }
}
fn shortcut(j: usize) -> u8 {
    b'0' + ((j + 1) % 10) as u8
}
struct Grip {
    source: Source,
    start: Option<(f32, f32)>,
    turns: u8,
}
impl Grip {
    fn pressed(g: &Canvas, source: Source) -> Self {
        Self {
            source,
            start: Some((g.mx, g.my)),
            turns: 0,
        }
    }
}

pub struct Editor {
    pub craft: Craft,
    pub report: Report,
    selected: Option<usize>,
    grip: Option<Grip>,
    orbit: spatial::Orbit,
    tools: Tools,
    stage_scroll: usize,
    undo: VecDeque<Craft>,
    redo: Vec<Craft>,
    notice: Option<(&'static str, f32)>,
}
impl Default for Editor {
    fn default() -> Self {
        let craft = Craft::default();
        let report = craft.check();
        Self {
            craft,
            report,
            selected: None,
            grip: None,
            orbit: spatial::Orbit::default(),
            tools: Tools::default(),
            stage_scroll: 0,
            undo: VecDeque::new(),
            redo: Vec::new(),
            notice: None,
        }
    }
}
fn path() -> io::Result<PathBuf> {
    let home = std::env::var_os("HOME").ok_or_else(|| io::Error::other("No home folder"))?;
    Ok(PathBuf::from(home).join("Library/Application Support/Klone Space Program/kestrel.craft"))
}
fn save(c: &Craft) -> io::Result<()> {
    let dest = path()?;
    fs::create_dir_all(dest.parent().expect("save path has a parent"))?;
    let tmp = dest.with_extension("craft.tmp");
    fs::write(&tmp, c.encode())?;
    fs::rename(tmp, dest)
}
fn load() -> Result<Craft, &'static str> {
    let file = path().map_err(|_| "Save folder unavailable")?;
    if fs::metadata(&file).is_ok_and(|meta| meta.len() > Craft::MAX_SAVE_BYTES as u64) {
        return Err("Design too large");
    }
    let text = fs::read_to_string(file).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            "No saved design yet"
        } else {
            "Cannot read design"
        }
    })?;
    Craft::decode(&text)
}

impl Editor {
    pub fn notify(&mut self, what: &'static str) {
        self.notice = Some((what, 3.));
    }
    fn changed(&mut self, report: Report, selected: Option<usize>) {
        self.report = report;
        self.selected = selected;
        self.grip = None;
        self.stage_scroll = 0;
        self.notice = None;
    }
    fn commit(&mut self, craft: Craft, report: Report, selected: Option<usize>) {
        if self.undo.len() == 64 {
            self.undo.pop_front();
        }
        self.undo
            .push_back(std::mem::replace(&mut self.craft, craft));
        self.redo.clear();
        self.changed(report, selected);
    }
    fn replace(&mut self, c: Craft) {
        self.orbit = spatial::Orbit::default();
        let report = c.check();
        self.commit(c, report, None);
    }
    fn history(&mut self, back: bool) {
        let old = if back {
            self.undo.pop_back()
        } else {
            self.redo.pop()
        };
        if let Some(old) = old {
            let other = std::mem::replace(&mut self.craft, old);
            if back {
                self.redo.push(other)
            } else {
                self.undo.push_back(other)
            }
            self.changed(self.craft.check(), None);
        }
    }
    fn apply(&mut self, edit: Result<(Craft, usize), &'static str>) {
        match edit {
            Ok((craft, index)) => {
                let report = craft.check();
                self.commit(craft, report, Some(index));
            }
            Err(problem) => self.notify(problem),
        }
    }
    fn remove(&mut self, i: usize) {
        match self.craft.removed(i) {
            Ok(craft) => {
                let report = craft.check();
                self.commit(craft, report, None);
            }
            Err(problem) => self.notify(problem),
        }
    }
    fn rotate(&mut self, i: usize, left: bool) {
        let mut c = self.craft.clone();
        self.apply(c.rotate(i, left).map(|()| (c, i)));
    }
    fn restore(&mut self) {
        match load() {
            Ok(c) => {
                self.replace(c);
                self.notify("Design loaded")
            }
            Err(e) => self.notify(e),
        }
    }
    fn persist(&mut self) {
        match save(&self.craft) {
            Ok(()) => self.notify("Design saved"),
            Err(e) => {
                eprintln!("Cannot save craft: {e}");
                self.notify("Could not save design")
            }
        }
    }
    fn keys(&mut self, g: &Canvas) {
        if g.hit(b'Z') {
            self.history(true)
        }
        if g.hit(b'Y') {
            self.history(false)
        }
        if g.hit(b'S') {
            self.persist()
        }
        if g.hit(b'L') {
            self.restore()
        }
        if g.hit(b'C') {
            self.orbit = spatial::Orbit::default();
        }
        if g.hit(27) {
            self.selected = None;
            self.grip = None;
        }
        if let Some(grip) = &mut self.grip {
            if g.hit(b'Q') != g.hit(b'E') {
                grip.turns = (grip.turns + if g.hit(b'Q') { 23 } else { 1 }) % 24;
            }
            return;
        }
        if let Some(sel) = self.selected {
            if g.hit(8) || g.hit(127) {
                self.remove(sel)
            } else if g.hit(b'Q') != g.hit(b'E') {
                self.rotate(sel, g.hit(b'Q'));
            } else {
                let up = g.i.hits[crate::platform::UP] != 0;
                if up || g.i.hits[crate::platform::DOWN] != 0 {
                    self.apply(self.craft.nudge(sel, up, control(g)));
                }
            }
        }
        for (j, p) in PARTS.into_iter().enumerate() {
            if g.hit(shortcut(j)) {
                self.auto_add(p, control(g))
            }
        }
    }
    fn catalogue(&mut self, g: &mut Canvas) -> Option<(Part, f32)> {
        let r = rect(12., TOP + 14., LEFT - 16., 525.);
        panel(g, r);
        screw(g, r.x + 12., r.y + 19.);
        screw(g, r.right() - 12., r.y + 19.);
        g.txt(r.x + 26., r.y + 10., 15., WHITE, BOLD, "PARTS");
        stripes(g, r.right() - 78., r.y + 15., 5);
        let mut tooltip = None;
        for (j, p) in PARTS.into_iter().enumerate() {
            let tile = rect(
                r.x + 9. + 92. * (j % 2) as f32,
                r.y + 38. + 92. * (j / 2) as f32,
                88.,
                88.,
            );
            let c = switch(g, tile, true);
            let well = rect(tile.x + 4., tile.y + 4., tile.w - 8., 58.);
            bevel(g, well, 3., 0x15212bff, 0x354656ff);
            model::icon(g, p, well.cx(), well.cy(), 49.);
            g.txt(
                tile.x + 8.,
                tile.y + 7.,
                11.,
                if g.over(tile) { AMBER } else { STEEL },
                MONO,
                shortcut(j) as char,
            );
            g.center(tile.cx(), tile.y + 65., 13., c, BOLD, part_label(p));
            if g.clicked(tile) {
                self.grip = Some(Grip::pressed(g, Source::New(p)));
            }
            if g.over(tile) && self.grip.is_none() {
                tooltip = Some((p, tile.y));
            }
        }
        g.center(
            r.cx(),
            r.bottom() - 24.,
            12.,
            WHITE,
            NORMAL,
            "Click to fit or drag to place",
        );
        tooltip
    }

    fn telemetry(&self, g: &mut Canvas, preview: Option<&Candidate>) {
        let r = rect(12., g.h - FOOT - 187., LEFT - 16., 173.);
        panel(g, r);
        screw(g, r.x + 12., r.y + 18.);
        let (report, count) = if let Some(edit) = preview {
            g.txt(r.x + 25., r.y + 10., 14., MINT, BOLD, "PREVIEW");
            (&edit.report, edit.craft.count())
        } else {
            g.txt(r.x + 25., r.y + 10., 14., WHITE, BOLD, "VEHICLE");
            (&self.report, self.craft.count())
        };
        g.right(
            r.right() - 13.,
            r.y + 11.,
            12.,
            STEEL,
            MONO,
            format_args!("{count:02} {}", if count == 1 { "PART" } else { "PARTS" }),
        );
        let glass = rect(r.x + 8., r.y + 35., r.w - 16., r.h - 44.);
        well(g, glass);
        for (j, (label, value, prec, unit)) in [
            ("Mass", report.mass / 1000., 2, "t"),
            ("Delta-v", report.dv, 0, "m/s"),
            ("TWR", report.twr(), 2, "x"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = glass.y + 14. + j as f32 * 40.;
            if j > 0 {
                g.fill(rect(glass.x + 9., y - 12., glass.w - 18., 1.), 0x2c3f45ff);
            }
            g.txt(glass.x + 10., y, 13., WHITE, BOLD, label);
            digits(g, glass.right() - 40., y, value, prec, MINT);
            g.txt(glass.right() - 33., y + 2., 12., STEEL, MONO, unit);
        }
    }
    fn in_bay(&mut self, g: &mut Canvas, bay: Rect, show_ruler: bool) -> Option<Candidate> {
        let work = rect(LEFT, bay.y, bay.w - LEFT - RIGHT, bay.h);
        let over_tools = g.over(Tools::bounds(g.w));
        self.orbit
            .update_bay(g, work, self.grip.is_none() && !over_tools);
        let size = self.report.size;
        let inside = g.over(work) && !over_tools;
        if let Some(grip) = &mut self.grip {
            let source = grip.source;
            if let Some((x, y)) = grip.start
                && (x - g.mx).hypot(y - g.my) > 6.
            {
                grip.start = None;
                if let Source::Existing(i) = source
                    && self.craft.is_mount(i)
                {
                    self.tools.grab_ring(self.craft.copies(i));
                }
            }
            let dragging = grip.start.is_none();
            if dragging && inside {
                let camera = spatial::bay_camera(bay, &self.orbit, size);
                let turns = grip.turns;
                match self.drag_target(g, work, &camera, source, turns) {
                    Ok(edit) => {
                        spatial::bay(g, bay, &self.orbit, edit.report.instances(), size);
                        let base_drop = edit.report.size.axial - size.axial - edit.lift;
                        spatial::preview(g, edit.index, edit.lift, base_drop);
                        if g.i.released {
                            self.commit(edit.craft, edit.report, Some(edit.index));
                            return None;
                        }
                        return Some(edit);
                    }
                    Err(reason) => {
                        let y = work.y + 87.;
                        g.rounded(rect(work.cx() - 163., y - 13., 326., 26.), 6., 0x1b1715ec);
                        g.center(work.cx(), y - 8., 13., AMBER, BOLD, reason);
                        if g.i.released {
                            self.notify(reason)
                        }
                    }
                }
            }
            if g.i.released {
                self.grip = None;
                match source {
                    Source::New(p) if !dragging => self.auto_add(p, control(g)),
                    Source::Existing(i) if dragging && g.mx < LEFT && g.over(bay) => self.remove(i),
                    _ => {}
                }
            }
        }
        let size = self.report.size;
        let height = size.height();
        let camera = spatial::bay(
            g,
            bay,
            &self.orbit,
            self.report.instances(),
            self.report.size,
        );
        let hover =
            if inside && self.grip.is_none() && !g.i.right_down && (!g.i.down || g.i.pressed) {
                camera.pick(g)
            } else {
                None
            };
        if g.i.pressed && inside {
            self.selected = hover;
            if g.i.down {
                self.grip = hover.map(|index| Grip::pressed(g, Source::Existing(index)));
            }
        }
        spatial::highlight(g, self.selected, hover);

        if self.craft.is_empty() {
            let x = bay.cx();
            g.rounded(rect(x - 154., bay.cy() - 42., 308., 84.), 9., 0x101a24ec);
            g.center(x, bay.cy() - 28., 18., WHITE, BOLD, "Start a new vehicle");
            g.center(
                x,
                bay.cy() + 4.,
                14.,
                MUTED,
                NORMAL,
                "Click or drag a stack part to begin",
            );
        } else if height > 0. && show_ruler {
            // Project each metre separately: the two ends are at different depths
            // while looking down on the vehicle.
            let (_, tip) = camera.socket(-size.overhang);
            let (_, base) = camera.socket(size.axial);
            let rail = work.x + 68.;
            let lo = work.y + 16.;
            let hi = work.bottom() - 16.;
            let mut mark = |a, b| {
                g.line(a, b, 2.6, 0x10182188);
                g.line(a, b, 1., 0xe0ebf6bb);
            };
            mark((rail, tip.clamp(lo, hi)), (rail, base.clamp(lo, hi)));
            for y in [tip, base] {
                if (lo..=hi).contains(&y) {
                    mark((rail - 5., y), (rail + 10., y));
                }
            }
            for metre in 1..height.ceil() as usize {
                let (_, y) = camera.socket(metre as f32 - size.overhang);
                if (lo..=hi).contains(&y) {
                    let tick = if metre % 5 == 0 { 9. } else { 4. };
                    mark((rail, y), (rail + tick, y));
                }
            }
            let mid = camera.socket(height * 0.5 - size.overhang).1.clamp(lo, hi);
            g.rounded(rect(rail - 36., mid - 13., 72., 26.), 5., 0x101821ef);
            g.center(
                rail,
                mid - 8.,
                12.,
                WHITE,
                MONO,
                format_args!("{height:.2} m"),
            );
        }
        None
    }
    fn stages(&mut self, g: &mut Canvas, preview: Option<&Candidate>) {
        let (craft, report, selected) = match preview {
            Some(edit) => (&edit.craft, &edit.report, Some(edit.index)),
            None => (&self.craft, &self.report, self.selected),
        };
        let groups = &report.groups;
        if groups.is_empty() {
            return;
        }
        let available = g.h - TOP - FOOT - 28. - if selected.is_some() { 169. } else { 0. };
        let n = (((available - 46.) / 129.) as usize)
            .max(1)
            .min(groups.len());
        let h = 46. + 129. * n as f32;
        let rack = rect(g.w - RIGHT + 4., g.h - FOOT - 14. - h, RIGHT - 16., h);
        let max_scroll = groups.len() - n;
        self.stage_scroll = self.stage_scroll.min(max_scroll);
        if g.over(rack) && g.i.scroll != 0. {
            self.stage_scroll = (self.stage_scroll as i32 - g.i.scroll.signum() as i32)
                .clamp(0, max_scroll as i32) as usize;
        }
        panel(g, rack);
        screw(g, rack.x + 12., rack.y + 19.);
        g.txt(rack.x + 25., rack.y + 10., 15., WHITE, BOLD, "STAGING");
        if max_scroll > 0 {
            g.right(rack.right() - 12., rack.y + 12., 11., AMBER, MONO, "SCROLL");
        } else {
            stripes(g, rack.right() - 69., rack.y + 15., 4);
            screw(g, rack.right() - 12., rack.y + 19.);
        }
        for (index, group) in groups
            .iter()
            .rev()
            .enumerate()
            .skip(self.stage_scroll)
            .take(n)
        {
            let y = rack.y + 38. + 129. * (index - self.stage_scroll) as f32;
            let r = rect(rack.x + 8., y, rack.w - 16., 124.);
            let active = selected.is_some_and(|k| group.parts.contains(&k));
            let c = if index == 0 { AMBER } else { MINT };
            bevel(
                g,
                r,
                5.,
                if active { AMBER } else { BLACK },
                if active { AMBER } else { 0x86939dff },
            );
            bevel(g, r.inset(1.5), 4., 0x263441ff, 0x15212bff);
            let badge = rect(r.x + 7., y + 7., 34., 26.);
            bevel(g, badge, 4., c, mix(c, BLACK, 0.2));
            g.center(
                badge.cx(),
                badge.y + 3.,
                16.,
                BLACK,
                MONO,
                format_args!("{:02}", groups.len() - index - 1),
            );
            let count = group.count;
            let icons = group.parts.len();
            g.txt(
                r.x + 50.,
                y + 10.,
                15.,
                WHITE,
                BOLD,
                format_args!("{count} {}", if count == 1 { "part" } else { "parts" }),
            );
            if group.stage.radial {
                g.right(r.right() - 30., y + 13., 11., c, MONO, "DROP");
            }
            lamp(
                g,
                r.right() - 16.,
                y + 20.,
                if active || index == 0 { c } else { 0x4e656aff },
            );
            let slots = icons.min(5);
            let step = 34.;
            let first = r.cx() - slots as f32 * step * 0.5;
            if g.clicked(r) {
                self.selected = group.parts.last().copied();
            }
            for (k, j) in group.parts.iter().copied().take(slots).enumerate() {
                let tile = rect(first + step * k as f32 + 1., y + 40., step - 2., 34.);
                let color = if g.over(tile) || selected == Some(j) {
                    AMBER
                } else {
                    0x53616eff
                };
                bevel(g, tile, 3., color, color);
                bevel(g, tile.inset(1.), 2., 0x0f1921ff, 0x33414fff);
                if icons > 5 && k == 4 {
                    g.center(
                        tile.cx(),
                        tile.cy() - 7.,
                        12.,
                        WHITE,
                        MONO,
                        format_args!("+{}", icons - 4),
                    );
                } else {
                    model::icon(g, craft.part(j).unwrap(), tile.cx(), tile.cy(), 26.);
                    let copies = craft.copies(j);
                    if copies > 1 {
                        g.rounded(rect(tile.x + 14., tile.y + 20., 18., 13.), 2., 0x11171df5);
                        g.right(
                            tile.right() - 1.,
                            tile.y + 20.,
                            10.,
                            MINT,
                            MONO,
                            format_args!("{copies}x"),
                        );
                    }
                    if g.clicked(tile) {
                        self.selected = Some(j);
                    }
                }
            }
            let x = r.x + 10.;
            g.txt(
                x,
                y + 81.,
                13.,
                c,
                MONO,
                format_args!("{:.0} m/s", group.dv),
            );
            g.right(
                r.right() - 10.,
                y + 81.,
                12.,
                STEEL,
                MONO,
                format_args!("{:.0} kN", group.stage.thrust / 1000.),
            );
            let fraction = (group.dv / report.dv.max(1.)) as f32;
            for k in 0..23 {
                g.fill(
                    rect(x + 7.3 * k as f32, y + 105., 5.6, 7.),
                    if (k as f32 + 0.5) < 23. * fraction {
                        c
                    } else {
                        0x344550ff
                    },
                );
            }
        }
    }

    fn selection(&mut self, g: &mut Canvas) {
        let Some(j) = self.selected else { return };
        let p = self.craft.part(j).unwrap();
        let r = rect(g.w - RIGHT + 4., TOP + 14., RIGHT - 16., 155.);
        panel(g, r);
        lamp(g, r.x + 17., r.y + 20., AMBER);
        g.txt(r.x + 31., r.y + 10., 15., WHITE, BOLD, p.spec().title);
        let x = r.x + 10.;
        let y = r.y + 38.;
        well(g, rect(x, y, r.w - 20., 30.));
        let copies = self.craft.copies(j);
        g.txt(
            x + 9.,
            y + 7.,
            12.,
            STEEL,
            MONO,
            format_args!("WET  {copies}x"),
        );
        g.right(
            r.right() - 20.,
            y + 6.,
            13.,
            MINT,
            MONO,
            format_args!(
                "{:.0} kg",
                (p.spec().dry + p.spec().fuel) * f64::from(copies)
            ),
        );
        let rot = self.craft.degrees(j);
        g.center(
            r.cx(),
            y + 45.,
            13.,
            WHITE,
            MONO,
            format_args!("{} deg", rot),
        );
        let turn_left = key(g, rect(x, y + 36., 51., 31.), "<  Q", false);
        let turn_right = key(g, rect(r.right() - 61., y + 36., 51., 31.), "E  >", false);
        if turn_left || turn_right {
            self.rotate(j, turn_left);
        }
        for (i, (dx, w, label)) in [(0., 46., "Up"), (49., 57., "Down"), (109., 73., "Remove")]
            .into_iter()
            .enumerate()
        {
            if key(g, rect(x + dx, y + 74., w, 32.), label, false) {
                match i {
                    0 | 1 => self.apply(self.craft.nudge(j, i == 0, control(g))),
                    2 => self.remove(j),
                    _ => {}
                }
            }
        }
    }
    fn toolbar(&mut self, g: &mut Canvas) -> bool {
        g.gradient(rect(0., 0., g.w, TOP), 0x596774ff, 0x26313aff);
        g.fill(rect(0., 1., g.w, 1.), 0xb4c0c6ff);
        g.fill(rect(0., TOP - 3., g.w, 3.), BLACK);
        g.fill(rect(0., TOP - 5., g.w, 1.), 0x697b88ff);
        screw(g, 10., 11.);
        screw(g, 10., 51.);
        g.triangle((24., 46.), (43., 13.), (40., 36.), AMBER);
        g.triangle((43., 13.), (59., 46.), (45., 37.), AMBER);
        g.line((28., 40.), (54., 23.), 2., AMBER);
        g.txt(68., 10., 18., WHITE, BOLD, "ASSEMBLY");
        g.txt(69., 33., 12., STEEL, MONO, "BAY  01");
        for (j, label) in ["New", "Demo", "Save", "Load"].into_iter().enumerate() {
            let r = rect(186. + j as f32 * 82., 11., 78., 40.);
            let c = switch(g, r, true);
            toolbar_icon(g, j, r.x + 18., r.cy(), c);
            g.txt(r.x + 33., r.cy() - 8., 13., c, BOLD, label);
            if g.clicked(r) {
                match j {
                    0 => self.replace(Craft::empty()),
                    1 => self.replace(Craft::default()),
                    2 => self.persist(),
                    _ => self.restore(),
                }
            }
        }
        let plate = rect(g.w * 0.5 - 118., 10., 236., 42.);
        well(g, plate);
        g.center(plate.cx(), plate.y + 8., 19., WHITE, BOLD, "Kestrel");
        for x in [plate.x + 16., plate.right() - 48.] {
            g.fill(rect(x, plate.cy(), 32., 1.), 0x617379ff);
        }
        for j in 0..2 {
            let r = rect(plate.right() + 17. + j as f32 * 48., 11., 44., 40.);
            let enabled = if j == 0 {
                !self.undo.is_empty()
            } else {
                !self.redo.is_empty()
            };
            let c = switch(g, r, enabled);
            let d = if j == 0 { 1. } else { -1. };
            let x = r.cx();
            let y = r.cy();
            g.line((x - 9. * d, y - 4.), (x + 3. * d, y - 4.), 2.6, c);
            g.triangle(
                (x - 11. * d, y - 4.),
                (x - 4. * d, y - 10.),
                (x - 4. * d, y + 2.),
                c,
            );
            let (a, b) = if j == 0 { (-1.57, 1.57) } else { (1.57, 4.71) };
            g.arc((x + 3. * d, y + 2.), 6., a, b, 2.6, c);
            g.line((x + 3. * d, y + 8.), (x - 5. * d, y + 8.), 2.6, c);
            if g.clicked(r) && enabled {
                self.history(j == 0);
            }
        }
        let launch = rect(g.w - 173., 8., 159., 46.);
        if let Some((text, t)) = self.notice {
            let xx = (plate.right() + 126. + launch.x) * 0.5;
            let size = if text.len() > 29 { 12. } else { 14. };
            g.center(xx, 31. - size * 0.65, size, AMBER, BOLD, text);
            self.notice = (t > g.i.dt).then_some((text, t - g.i.dt));
        }
        let enabled = !self.craft.is_empty() && self.grip.is_none();
        let (a, b, edge) = if !enabled {
            (0x445761ff, 0x25313aff, STEEL)
        } else if g.over(launch) {
            (0x8ffbb8ff, 0x38bd83ff, WHITE)
        } else {
            (0x60e69cff, 0x28ae73ff, 0x99fac3ff)
        };
        bevel(g, launch, 8., BLACK, BLACK);
        bevel(g, launch.inset(2.), 6., edge, 0x145a3bff);
        bevel(g, launch.inset(4.), 4., a, b);
        let label = if enabled { 0x0d2c22ff } else { STEEL };
        let x = launch.x + 29.;
        let y = launch.cy();
        for dy in [-4., 3.] {
            g.line((x - 8., y + dy + 4.), (x, y + dy - 3.), 3., label);
            g.line((x, y + dy - 3.), (x + 8., y + dy + 4.), 3., label);
        }
        g.txt(x + 19., y - 12., 18., label, BOLD, "LAUNCH");
        enabled && (g.clicked(launch) || g.hit(13))
    }

    fn controls(&mut self, g: &mut Canvas) {
        let y = g.h - FOOT;
        g.gradient(rect(0., y, g.w, FOOT), 0x394754ff, 0x1d2833ff);
        g.fill(rect(0., y, g.w, 1.5), STEEL);
        let mut x = 16.;
        for (binding, action) in [
            ("RMB", "Orbit"),
            ("Scroll", "Zoom"),
            ("Shift+Scroll", "Pan"),
            ("X", "Symmetry"),
            ("Ctrl", "Insert"),
            ("Q / E", "Rotate"),
            ("Del", "Remove"),
            ("Z / Y", "Undo / redo"),
        ] {
            let w = crate::platform::measure(binding, 12., MONO) + 18.;
            let r = rect(x, y + 9., w, 26.);
            bevel(g, r, 4., 0x1a232cff, 0x11181eff);
            g.center(r.cx(), r.y + 5., 12., WHITE, MONO, binding);
            g.txt(r.right() + 8., r.y + 5., 13., WHITE, NORMAL, action);
            x = r.right() + 31. + crate::platform::measure(action, 13., NORMAL);
        }
        let x = g.w - 208.;
        g.txt(x - 49., y + 15., 12., STEEL, MONO, "VIEW");
        for (j, label) in ["-", "+"].into_iter().enumerate() {
            if key(g, rect(x + j as f32 * 100., y + 7., 32., 30.), label, false) {
                self.orbit.zoom =
                    (self.orbit.zoom + if j == 0 { -0.1 } else { 0.1 }).clamp(0.4, 3.);
            }
        }
        well(g, rect(x + 34., y + 7., 64., 30.));
        g.center(
            x + 66.,
            y + 13.,
            14.,
            MINT,
            MONO,
            format_args!("{:.0}%", self.orbit.zoom * 100.),
        );
        if key(g, rect(x + 136., y + 7., 60., 30.), "Reset", false) {
            self.orbit = spatial::Orbit::default();
        }
    }
    pub fn draw(&mut self, g: &mut Canvas, time: f32) -> bool {
        self.keys(g);
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        g.scene(0, bay, time);
        self.tools.draw(g);
        let hover = self.catalogue(g);
        // Text is composited after all plates, so hide the ruler behind the
        // open specification panel, including its floating height label.
        let preview = self.in_bay(g, bay, hover.is_none());
        self.telemetry(g, preview.as_ref());
        let had_selection = self.selected.is_some() && preview.is_none();
        self.stages(g, preview.as_ref());
        // A tall stage rack can occupy the inspector's space until selection.
        // The press that opened it must not also actuate a newly exposed key.
        if had_selection {
            self.selection(g);
        }
        self.controls(g);
        let launch = self.toolbar(g);
        if let Some((part, y)) = hover {
            info(g, part, y.max(Tools::bounds(g.w).bottom() + 6.));
        }
        if let Some(grip) = &self.grip
            && grip.start.is_none()
            && g.i.down
            && g.over(bay)
            && preview.is_none()
        {
            let p = match grip.source {
                Source::New(p) => p,
                Source::Existing(i) => self.craft.part(i).unwrap(),
            };
            model::icon(g, p, g.mx + 30., g.my + 20., 48.);
        }
        launch
    }
}
fn info(g: &mut Canvas, p: Part, y: f32) {
    let spec = p.spec();
    let r = rect(
        LEFT + 8.,
        y,
        232.,
        if spec.thrust > 0. { 211. } else { 156. },
    );
    panel(g, r);
    let x = r.x + 14.;
    g.txt(x, y + 10., 16., WHITE, BOLD, spec.title);
    g.txt(x, y + 33., 12., AMBER, MONO, spec.kind);
    screw(g, r.right() - 13., y + 16.);
    well(g, rect(r.x + 7., y + 56., r.w - 14., r.h - 63.));
    let mut line = |j: usize, name: &str, value: std::fmt::Arguments| {
        let yy = y + 68. + j as f32 * 27.;
        g.txt(x + 4., yy, 13., STEEL, BOLD, name);
        g.right(r.right() - 16., yy, 13., MINT, MONO, value);
    };
    line(0, "Dry mass", format_args!("{:.0} kg", spec.dry));
    line(1, "Fuel", format_args!("{:.0} kg", spec.fuel));
    line(
        2,
        if p == Part::Radial {
            "Width"
        } else {
            "Diameter"
        },
        format_args!("{:.2} m", spec.width),
    );
    if spec.thrust > 0. {
        line(3, "Thrust", format_args!("{:.0} kN", spec.thrust / 1000.));
        line(4, "Isp", format_args!("{:.0} s", spec.isp));
    }
}

fn toolbar_icon(g: &mut Canvas, i: usize, x: f32, y: f32, c: Color) {
    let mut line = |a, b, d, e| g.line((x + a, y + b), (x + d, y + e), 1.7, c);
    match i {
        0 => {
            line(-7., -8., 3., -8.);
            line(3., -8., 7., -4.);
            line(7., -4., 7., 8.);
            line(7., 8., -7., 8.);
            line(-7., 8., -7., -8.);
            line(0., -3., 0., 4.);
            line(-4., 0.5, 4., 0.5);
        }
        1 => {
            line(0., -9., -4., -1.);
            line(0., -9., 4., -1.);
            for s in [-1., 1.] {
                line(s * 4., -1., s * 4., 6.);
                line(s * 4., 0., s * 8., 7.);
                line(s * 8., 7., s * 4., 6.);
            }
            line(-4., 6., 4., 6.);
            g.circle(x, y, 1.6, c);
        }
        2 => {
            line(-8., -8., 5., -8.);
            line(5., -8., 8., -5.);
            line(8., -5., 8., 8.);
            line(8., 8., -8., 8.);
            line(-8., 8., -8., -8.);
            g.fill(rect(x - 4., y - 7., 7., 5.), c);
            g.fill(rect(x - 5., y + 2., 10., 6.), c);
        }
        _ => {
            line(-8., -8., -2., -8.);
            line(-2., -8., 0., -5.);
            line(0., -5., 7., -5.);
            line(7., -5., 7., -1.);
            line(-8., -8., -8., 7.);
            g.quad(
                [
                    (x - 5., y - 2.),
                    (x + 10., y - 2.),
                    (x + 7., y + 7.),
                    (x - 8., y + 7.),
                ],
                [c; 4],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{self, Frame, Input, test_input};
    use Part::*;

    fn draw(e: &mut Editor, input: Input) -> Frame {
        let mut frame = Frame::default();
        e.draw(&mut Canvas::new(&mut frame, &input), 0.);
        frame
    }
    fn keypress(e: &mut Editor, key: u8, ctrl: bool) {
        let mut input = test_input();
        input.hits[key as usize] = 1;
        input.keys[platform::CONTROL] = u8::from(ctrl);
        draw(e, input);
    }
    fn camera(e: &Editor) -> spatial::Camera {
        let i = test_input();
        spatial::bay_camera(
            rect(0., TOP, i.width, i.height - TOP - FOOT),
            &e.orbit,
            e.report.size,
        )
    }
    fn grab(e: &mut Editor, part: Part) {
        let j = PARTS.iter().position(|&p| p == part).unwrap();
        draw(
            e,
            Input {
                pressed: true,
                down: true,
                mx: 65. + 92. * (j % 2) as f32,
                my: TOP + 90. + 92. * (j / 2) as f32,
                ..test_input()
            },
        );
        assert!(matches!(e.grip.as_ref().unwrap().source,Source::New(p) if p==part));
    }
    fn drag(e: &mut Editor, (mx, my): (f32, f32), ctrl: bool, release: bool) -> Frame {
        let mut i = Input {
            mx,
            my,
            down: !release,
            released: release,
            release_control: ctrl,
            ..test_input()
        };
        // Exercise a modifier change between mouse-up and the next frame.
        i.keys[platform::CONTROL] = u8::from(ctrl != release);
        draw(e, i)
    }

    #[test]
    fn ctrl_is_sampled_at_drop_and_an_invalid_drop_leaves_history_intact() {
        let mut e = Editor::default();
        let at = camera(&e).socket(7.35); // between gear and Pico
        grab(&mut e, Split);
        let preview = drag(&mut e, at, true, false);
        assert_eq!(preview.scene[11], 3.);
        assert!(preview.texts.iter().any(|t| t.text == "PREVIEW"));
        assert_eq!(e.craft, Craft::default());
        drag(&mut e, at, false, true);
        assert_eq!(e.craft, Craft::default());
        assert!(e.undo.is_empty());

        grab(&mut e, Split);
        assert_eq!(drag(&mut e, at, false, false).scene[11], -1.);
        drag(&mut e, at, true, true);
        assert_eq!(e.craft.part(3), Some(Split));
        assert_eq!(e.report.groups.len(), 3);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, Craft::default());
        grab(&mut e, Engine);
        drag(&mut e, at, true, true);
        assert_eq!(e.craft, Craft::default());
        keypress(&mut e, b'Y', false);
        assert_eq!(e.report.groups.len(), 3);
        grab(&mut e, Tank);
        drag(&mut e, (360., 420.), false, true);
        assert_eq!(e.craft.count(), 11);
    }

    #[test]
    fn keyboard_demo_and_retrofit_under_existing_boosters() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        for &key in b"123459678" {
            keypress(&mut e, key, false)
        }
        assert_eq!(e.craft, Craft::default());
        assert_eq!(e.report.mass, 30000.);
        keypress(&mut e, b'2', false);
        assert_eq!(e.craft, Craft::default());
        keypress(&mut e, b'2', true);
        assert_eq!(e.craft.part(7), Some(Tank));
        keypress(&mut e, b'Z', false);
        let b = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Booster)
            .unwrap();
        let at = camera(&e).project(b.x, (b.depth + b.bottom()) * 0.5, b.z);
        grab(&mut e, Radial);
        drag(&mut e, at, true, true);
        assert_eq!(e.report.groups.len(), 3);
        assert_eq!(e.report.groups[2].count, 4);
        assert_eq!(e.report.mass, 30090.);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, Craft::default());
    }

    #[test]
    fn surface_rail_and_side_nodes_share_symmetry_and_undo() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        keypress(&mut e, b'6', false);
        keypress(&mut e, b'X', false);
        keypress(&mut e, b'X', false);
        e.orbit.yaw = 0.83;
        let a = 47f32.to_radians();
        let at = camera(&e).project(1.7 * a.sin(), 3.53, 1.7 * a.cos());
        grab(&mut e, Radial);
        drag(&mut e, at, false, true);
        let rail = e.selected.unwrap();
        assert_eq!(e.craft.copies(rail), 4);
        assert_eq!(e.craft.degrees(rail), 45);
        let v = e.report.instances()[1];
        assert!((v.depth - 2.7).abs() < 1e-5);
        let at = camera(&e).project(v.x, v.depth + 0.8, v.z);
        keypress(&mut e, b'X', false); // Attachments inherit the rail symmetry.
        grab(&mut e, Tank);
        drag(&mut e, at, false, true);
        assert_eq!(e.report.groups.len(), 2);
        assert_eq!(e.craft.count(), 9);
        let tanks = e.craft.clone();
        let tank = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Tank)
            .unwrap();
        let at = camera(&e).project(tank.x, tank.bottom(), tank.z);
        grab(&mut e, Engine);
        drag(&mut e, at, false, true);
        assert_eq!(e.craft.count(), 13);
        assert_eq!(e.report.groups[1].stage.thrust, 260000.);
        keypress(&mut e, b'2', true);
        assert_eq!(e.craft.stack_len(), 1);
        assert_eq!(e.craft.count(), 17);
        keypress(&mut e, b'Z', false);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, tanks);
        keypress(&mut e, b'Y', false);
        assert_eq!(e.craft.count(), 13);
        e.selected = Some(rail);
        keypress(&mut e, 127, false);
        assert_eq!(e.craft.count(), 1);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft.count(), 13);
    }

    #[test]
    fn mode_toggle_free_angle_and_escape_cancel() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        keypress(&mut e, b'6', false);
        let a = 32f32.to_radians();
        let at = camera(&e).project(1.7 * a.sin(), 2.64, 1.7 * a.cos());
        keypress(&mut e, b'R', false);
        grab(&mut e, Tank);
        drag(&mut e, at, false, true);
        assert_eq!(e.craft.count(), 1);
        keypress(&mut e, b'R', false);
        keypress(&mut e, b'F', false);
        grab(&mut e, Tank);
        let preview = drag(&mut e, at, false, false);
        assert_eq!(preview.scene[11], 1.);
        keypress(&mut e, 27, false);
        drag(&mut e, at, false, true);
        assert_eq!(e.craft.count(), 1);
        grab(&mut e, Tank);
        let mut held = Input {
            mx: at.0,
            my: at.1,
            down: true,
            ..test_input()
        };
        held.hits[b'E' as usize] = 1;
        draw(&mut e, held);
        drag(&mut e, at, false, true);
        assert_eq!(e.craft.degrees(1), 47);
        // An oversized Atlas in the side column must not jump to the core.
        keypress(&mut e, b'8', false);
        assert_eq!(e.craft.count(), 3);
        let v = e.report.instances()[1];
        assert!((v.depth + Tank.spec().height * 0.5 - 2.64).abs() < 1e-5);
    }
}
