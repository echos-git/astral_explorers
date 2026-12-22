//! A weld preview owns input until Apply or Cancel. Camera motion is
//! independent of the frozen assembly. No scene mutation during hover.
use super::*;
use klone::craft::WeldSite;
use klone::flight::Vec3;

const WIDTH: f32 = 270.;
const PAGE: usize = 10;

struct Row {
    site: WeldSite,
    selected: bool,
}

impl Row {
    fn color(&self) -> Color {
        if self.site.blocked {
            RED
        } else if !self.selected {
            if self.site.installed { AMBER } else { STEEL }
        } else if self.site.installed {
            MINT
        } else {
            BLUE
        }
    }

    fn status(&self) -> &'static str {
        match (self.site.blocked, self.site.installed, self.selected) {
            (true, _, _) => "BLOCKED",
            (_, true, true) => "KEEP",
            (_, true, false) => "REMOVE",
            (_, false, true) => "ADD",
            _ => "SKIP",
        }
    }
}

pub(super) struct Preview {
    revision: u64,
    rows: Vec<Row>,
    page: usize,
}

fn project(c: &spatial::Camera, p: Vec3) -> (f32, f32) {
    c.project(p.x as f32, -p.y as f32, p.z as f32)
}

impl Preview {
    fn new(c: &Craft, revision: u64) -> Self {
        let first = c.welds().is_empty();
        let rows = c
            .weld_sites()
            .into_iter()
            .map(|site| Row {
                selected: !site.blocked && (site.installed || first),
                site,
            })
            .collect();
        Self {
            revision,
            rows,
            page: 0,
        }
    }

    fn edit(self, c: &Craft, revision: u64) -> Result<Craft, &'static str> {
        if self.revision != revision {
            return Err("Weld preview expired");
        }
        c.with_welds(
            self.rows
                .iter()
                .filter(|row| row.selected)
                .map(|row| row.site.slots)
                .collect(),
        )
    }

    fn marker_hit(&self, g: &Canvas, c: &spatial::Camera) -> Option<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let (x, y) = project(c, row.site.socket);
                let d2 = (x - g.mx).powi(2) + (y - g.my).powi(2);
                (d2 <= 16. * 16.).then_some((i, d2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|v| v.0)
    }

    fn markers(&self, g: &mut Canvas, c: &spatial::Camera, focus: Option<usize>, work: Rect) {
        for (i, row) in self.rows.iter().enumerate() {
            let p = row.site.socket;
            let (x, y) = project(c, p);
            if !work.inset(16.).has(x, y) || c.view_point(p).z < 0.1 {
                continue;
            }
            let active = focus == Some(i);
            let color = if active { WHITE } else { row.color() };
            let arm = row.site.normal * 0.68;
            let a = project(c, p - arm);
            let b = project(c, p + arm);
            g.line(a, b, 7., BLACK);
            g.line(a, b, 3., color);
            for (xx, yy) in [a, b] {
                g.circle(xx, yy, 5., BLACK);
                g.circle(xx, yy, 3., color);
            }
            g.circle(x, y, 13., INK);
            g.ring(x, y, 10.5, 2.5, color);
            if active {
                g.ring(x, y, 16., 1.6, AMBER);
            }
            if row.site.blocked {
                for s in [-1., 1.] {
                    g.line((x - 4., y + s * 4.), (x + 4., y - s * 4.), 2., RED);
                }
            } else {
                g.center(x, y - 7., 12., color, MONO, format_args!("{:02}", i + 1));
            }
        }
    }

    fn panel(&mut self, g: &mut Canvas, c: &spatial::Camera, work: Rect) {
        let x = g.w - WIDTH - 12.;
        let y = TOP + 14.;
        let count = self.rows.len();
        let pages = count.div_ceil(PAGE).max(1);
        let h = if count == 0 {
            204.
        } else {
            166. + count.min(PAGE) as f32 * 39.
        };
        let r = rect(x, y, WIDTH, h);
        panel(g, r);
        let over_marker = if g.over(work) {
            self.marker_hit(g, c)
        } else {
            None
        };
        if g.over(r) && g.i.scroll != 0. {
            self.page =
                (self.page as i32 - g.i.scroll.signum() as i32).clamp(0, pages as i32 - 1) as usize;
        }
        if let Some(i) = over_marker {
            self.page = i / PAGE;
        }
        lamp(g, x + 18., y + 21., BLUE);
        g.txt(x + 31., y + 12., 14., WHITE, BOLD, "TANK SEAMS");
        if pages > 1 {
            if key(g, rect(x + 154., y + 7., 27., 27.), "<", false) {
                self.page = (self.page + pages - 1) % pages;
            }
            if key(g, rect(x + 231., y + 7., 27., 27.), ">", false) {
                self.page = (self.page + 1) % pages;
            }
            g.center(
                x + 206.,
                y + 14.,
                12.,
                STEEL,
                MONO,
                format_args!("{}/{}", self.page + 1, pages),
            );
        }
        if count == 0 {
            well(g, rect(x + 10., y + 42., WIDTH - 20., h - 54.));
            g.txt(x + 23., y + 55., 14., GOLD, BOLD, "No adjacent tank walls");
            for (i, line) in [
                "Mount a tank on a tank wall.",
                "Extend both stacks until the",
                "next two tanks are side by side.",
                "The original mount already",
                "connects the first pair.",
            ]
            .iter()
            .enumerate()
            {
                g.txt(x + 23., y + 82. + i as f32 * 20., 13., WHITE, NORMAL, line);
            }
            return;
        }
        if key(g, rect(x + 11., y + 42., 121., 32.), "Select all", false) {
            for row in &mut self.rows {
                row.selected = !row.site.blocked;
            }
        }
        if key(g, rect(x + 138., y + 42., 121., 32.), "Clear all", false) {
            for row in &mut self.rows {
                row.selected = false;
            }
        }
        let blocked = self.rows.iter().filter(|r| r.site.blocked).count();
        let start = self.page * PAGE;
        let mut focus = over_marker;
        g.center(x + 29., y + 87., 11., STEEL, MONO, "ID");
        g.center(x + 91., y + 87., 11., STEEL, MONO, "PARTS");
        g.right(r.right() - 26., y + 87., 11., STEEL, MONO, "ACTION");
        for (i, row) in self.rows.iter_mut().enumerate().skip(start).take(PAGE) {
            let tile = rect(
                x + 11.,
                y + 107. + (i - start) as f32 * 39.,
                WIDTH - 22.,
                36.,
            );
            if g.over(tile) {
                focus = Some(i);
            }
            if !row.site.blocked && focus == Some(i) && g.i.pressed {
                row.selected = !row.selected;
            }
            let color = row.color();
            if focus == Some(i) {
                bevel(g, tile, 5., AMBER, AMBER);
                well(g, tile.inset(2.));
            } else {
                well(g, tile);
            }
            let [a, b] = row.site.slots;
            g.center(
                x + 29.,
                tile.cy() - 8.,
                13.,
                color,
                MONO,
                format_args!("{:02}", i + 1),
            );
            g.txt(
                x + 65.,
                tile.cy() - 8.,
                13.,
                WHITE,
                MONO,
                format_args!("{:02} + {:02}", a + 1, b + 1),
            );
            g.right(
                r.right() - 26.,
                tile.cy() - 8.,
                13.,
                color,
                MONO,
                row.status(),
            );
        }
        self.markers(g, c, focus, work);
        let line = r.bottom() - 45.;
        if blocked > 0 {
            g.center(
                r.cx(),
                line,
                12.,
                RED,
                BOLD,
                "Blocked pairs cross a separator",
            );
        } else {
            g.center(
                r.cx(),
                line,
                12.,
                STEEL,
                NORMAL,
                "Click a row or a numbered seam",
            );
        }
        g.center(
            r.cx(),
            line + 19.,
            12.,
            STEEL,
            NORMAL,
            "Each copy can be welded separately",
        );
    }
}

impl Editor {
    pub(crate) fn open_welds(&mut self) {
        self.part_window = None;
        self.right_click = None;
        self.welding = Some(Preview::new(&self.craft, self.revision));
    }

    pub(super) fn draw_welds(&mut self, g: &mut Canvas, time: f32, already_open: bool) {
        let mut plan = self.welding.take().unwrap();
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        let work = rect(0., TOP, g.w - WIDTH - 24., bay.h);
        if g.hit(b'C') {
            self.orbit = spatial::Orbit::default();
        }
        self.orbit.update_bay(g, work, false);
        g.scene(0, bay, time);
        let camera = floating::draw_bay(
            g,
            bay,
            &self.orbit,
            &self.craft,
            &self.report,
            self.report.size,
            0.,
        );
        spatial::highlight(g, None, None);
        plan.panel(g, &camera, work);
        let selected = plan.rows.iter().filter(|r| r.selected).count();
        let changed = plan.rows.iter().any(|r| r.selected != r.site.installed);

        g.gradient(rect(0., 0., g.w, TOP), 0x596774ff, 0x26313aff);
        g.fill(rect(0., TOP - 3., g.w, 3.), BLACK);
        screw(g, 11., 10.);
        screw(g, 11., 51.);
        for dx in [26., 53.] {
            bevel(g, rect(dx, 13., 22., 36.), 3., 0x93a4afff, 0x384654ff);
            well(g, rect(dx + 3., 17., 16., 28.));
        }
        g.line((36., 31.), (64., 31.), 4., BLUE);
        g.circle(50., 31., 6., WHITE);
        g.txt(90., 11., 18., WHITE, BOLD, "WELD");
        g.txt(91., 34., 12., STEEL, MONO, "ASSEMBLY");
        well(g, rect(208., 11., 185., 40.));
        g.txt(222., 23., 13., STEEL, MONO, "SEAMS SELECTED");
        g.right(379., 21., 16., MINT, MONO, format_args!("{selected:02}"));
        g.txt(
            423.,
            22.,
            14.,
            WHITE,
            NORMAL,
            "Welds carry loads and heat. Fuel routing stays the same.",
        );
        let cancel = key(g, rect(g.w - 289., 11., 120., 40.), "Esc   Cancel", false);
        let apply = key(
            g,
            rect(g.w - 163., 11., 150., 40.),
            "Enter   Apply",
            changed,
        );
        let y = g.h - FOOT;
        g.gradient(rect(0., y, g.w, FOOT), 0x394754ff, 0x1d2833ff);
        for (i, (color, label)) in [
            (BLUE, "New weld"),
            (MINT, "Installed"),
            (STEEL, "Skipped"),
            (AMBER, "Remove"),
            (RED, "Blocked"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 23. + i as f32 * 126.;
            lamp(g, x, y + 22., color);
            g.txt(x + 15., y + 14., 13., WHITE, BOLD, label);
        }
        g.right(
            g.w - 22.,
            y + 14.,
            13.,
            WHITE,
            NORMAL,
            "Right-drag to orbit     Scroll to zoom     C to reset",
        );
        if cancel || g.hit(27) || (already_open && g.hit(b'V')) {
            return;
        }
        if apply || g.hit(13) {
            if changed {
                match plan.edit(&self.craft, self.revision) {
                    Ok(craft) => {
                        let report = craft.check();
                        self.commit(craft, report, self.selected);
                        self.notify("Welds updated");
                    }
                    Err(problem) => self.notify(problem),
                }
            }
        } else {
            self.welding = Some(plan);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    #[test]
    fn physical_seam_toggle_batch_undo_and_stale_generation() {
        let mut editor = Editor::default();
        editor.replace(Craft::decode(include_str!("../../examples/weld-yard.craft")).unwrap());
        let before = editor.craft.clone();
        let live = Preview::new(&before, editor.revision);
        let index = live.rows[0].site.slots;
        let mut frame = Frame::default();
        let mut draw = |e: &mut Editor, input: Input| {
            assert!(e.draw(&mut Canvas::new(&mut frame, &input), 0.).is_none());
        };
        let hit = |key: u8| {
            let mut input = test_input();
            input.hits[key as usize] = 1;
            input
        };
        draw(&mut editor, hit(b'V'));
        let input = test_input();
        let camera = spatial::bay_camera(
            rect(0., TOP, input.width, input.height - TOP - FOOT),
            &editor.orbit,
            editor.report.size,
        );
        let (mx, my) = project(&camera, live.rows[0].site.socket);
        draw(
            &mut editor,
            Input {
                mx,
                my,
                pressed: true,
                ..input
            },
        );
        assert_eq!(editor.craft, before);
        draw(&mut editor, hit(13));
        let welded = editor.craft.clone();
        assert_eq!(welded.welds().len(), 3);
        assert!(!welded.welds().contains(&index));
        draw(&mut editor, hit(b'Z'));
        assert_eq!(editor.craft, before);
        assert_eq!(
            live.edit(&editor.craft, editor.revision),
            Err("Weld preview expired")
        );
        draw(&mut editor, hit(b'Y'));
        draw(&mut editor, hit(b'V'));
        draw(&mut editor, hit(27));
        assert_eq!(editor.craft, welded);
    }
}
