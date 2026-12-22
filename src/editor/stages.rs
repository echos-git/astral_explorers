//! Row zero is at the top. Each additional strip of four icons belongs to
//! the same row, so even a crowded stage can be reached with the wheel.
use super::*;

const ROW: f32 = 74.;
const WRAP: f32 = 43.;
const HEADER: f32 = 44.;
const FOOTER: f32 = 29.;
const COLUMNS: usize = 4;

#[derive(Clone, Copy)]
pub(super) struct Drag {
    row: usize,
    action: Option<usize>,
}

impl Editor {
    pub(super) fn stages(&mut self, g: &mut Canvas, preview: Option<&Candidate>) {
        let (craft, report, selected) = match preview {
            Some(edit) => (&edit.craft, &edit.report, Some(edit.index)),
            None => (&self.craft, &self.report, self.selected),
        };
        let groups = &report.groups;
        if groups.is_empty() {
            return;
        }
        let enabled = preview.is_none() && self.grip.is_none();
        let lines = groups
            .iter()
            .map(|group| group.actions.len().div_ceil(COLUMNS).max(1));
        let total: usize = lines.clone().sum();
        let clearance = if selected.is_some() { 211. } else { 0. };
        let available = g.h - TOP - FOOT - 28. - clearance - HEADER - FOOTER;
        let n = ((available / ROW) as usize).max(1).min(total);
        let max_scroll = total - n;
        // Offset from the bottom keeps ignition visible when adding stages.
        let mut scroll = self.stage_scroll.min(max_scroll);
        let window = |scroll: usize| {
            let start = max_scroll - scroll;
            let mut offset = 0;
            lines.clone().enumerate().filter_map(move |(row, count)| {
                let first = start.saturating_sub(offset);
                let end = (start + n).saturating_sub(offset).min(count);
                offset += count;
                (first < end).then_some((row, first, end))
            })
        };
        // One card per stage even when the top or bottom strip is clipped.
        let bounds = |scroll| {
            let cards = window(scroll).count();
            let h = HEADER + ROW * cards as f32 + WRAP * (n - cards) as f32 + FOOTER;
            rect(g.w - RIGHT + 4., g.h - FOOT - 14. - h, RIGHT - 16., h)
        };
        let mut rack = bounds(scroll);
        if enabled && g.over(rack) && g.i.scroll != 0. {
            scroll =
                (scroll as i32 + g.i.scroll.signum() as i32).clamp(0, max_scroll as i32) as usize;
            rack = bounds(scroll);
        }
        let visible = window(scroll);
        panel(g, rack);
        screw(g, rack.x + 13., rack.y + 21.);
        g.txt(rack.x + 26., rack.y + 12., 15., WHITE, BOLD, "STAGING");
        let mut edit = None;
        let mut inspect = None;
        if key(
            g,
            rect(rack.right() - 127., rack.y + 7., 77., 29.),
            if craft.custom_staging() {
                "Reset"
            } else {
                "Auto"
            },
            !craft.custom_staging(),
        ) && enabled
            && craft.custom_staging()
        {
            edit = Some(Ok(craft.auto_staging()));
            scroll = 0;
        }
        if key(
            g,
            rect(rack.right() - 47., rack.y + 7., 38., 29.),
            "+",
            false,
        ) && enabled
        {
            edit = Some(craft.insert_stage(0));
            scroll = max_scroll + 1;
        }

        let mut hover = None;
        let mut target = None;
        let mut hint = if max_scroll > 0 {
            "Scroll for more stages"
        } else {
            "Drag parts or stage numbers"
        };
        let drag = self.stage_drag;
        let mut top_y = rack.y + HEADER;
        for (row, first, end) in visible {
            let group = &groups[row];
            let y = top_y;
            let height = ROW + WRAP * (end - first - 1) as f32;
            top_y += height;
            let r = rect(rack.x + 8., y, rack.w - 16., height - 4.);
            if enabled && g.over(rect(r.x, y - 2., r.w, height)) {
                target = Some(row);
            }
            let receiving = drag.is_some_and(|d| d.row != row) && target == Some(row);
            let c = if row + 1 == groups.len() { AMBER } else { MINT };
            let active = selected.is_some_and(|i| group.actions.contains(&i));
            let edge = if receiving {
                MINT
            } else if active {
                AMBER
            } else {
                BLACK
            };
            bevel(
                g,
                r,
                5.,
                edge,
                if active || receiving {
                    edge
                } else {
                    0x788590ff
                },
            );
            let top = if receiving { 0x35634fff } else { 0x243440ff };
            bevel(g, r.inset(1.5), 4., top, 0x121d27ff);
            let badge = rect(r.x + 6., y + 6., 32., 36.);
            bevel(g, badge, 4., c, mix(c, BLACK, 0.28));
            g.center(
                badge.cx(),
                badge.y + 7.,
                16.,
                BLACK,
                MONO,
                format_args!("{row:02}"),
            );
            if enabled && g.clicked(badge) {
                self.stage_drag = Some(Drag { row, action: None });
            }
            if g.over(badge) {
                hint = "Drag number to swap stages";
            }
            let plus = rect(r.right() - 34., y + 5., 29., 29.);
            let minus = rect(plus.x, y + 36., 29., 29.);
            if key(g, plus, "+", false) && enabled {
                edit = Some(craft.insert_stage(row + 1));
            }
            if key(g, minus, "-", false) && enabled {
                edit = Some(craft.remove_stage(row));
            }
            if g.over(plus) {
                hint = "Add a stage below";
            }
            if g.over(minus) {
                hint = "Merge with adjacent stage";
            }
            if group.actions.is_empty() {
                g.center(r.cx(), y + 17., 12., STEEL, BOLD, "Drop here");
            }
            for (k, &i) in group
                .actions
                .iter()
                .take(end * COLUMNS)
                .skip(first * COLUMNS)
                .enumerate()
            {
                let tile = rect(
                    r.x + 42. + 34. * (k % COLUMNS) as f32,
                    y + 5. + WRAP * (k / COLUMNS) as f32,
                    32.,
                    39.,
                );
                let hot = enabled && g.over(tile);
                let p = craft.part(i).unwrap();
                let linked = craft.ring_number(i);
                let focus = selected == Some(i) || drag.is_some_and(|d| d.action == Some(i));
                let outline = if hot || focus {
                    AMBER
                } else if p.spec().thrust > 0. {
                    0x7696adff
                } else {
                    0xb48743ff
                };
                bevel(g, tile, 4., outline, outline);
                bevel(
                    g,
                    tile.inset(1.2),
                    3.,
                    if focus { 0x605035ff } else { 0x334452ff },
                    BLACK,
                );
                if linked.is_some() {
                    model::icon(g, p, tile.cx(), tile.y + 14., 24.);
                } else {
                    model::icon(g, p, tile.cx(), tile.cy(), 29.);
                }
                if let Some(number) = linked {
                    let copies = craft.copies(i);
                    g.center(
                        tile.cx(),
                        tile.y + 26.,
                        10.,
                        MINT,
                        MONO,
                        format_args!("{number} {copies}x"),
                    );
                }
                if hot {
                    hover = Some(i);
                    hint = config::title(p, craft.config(i).unwrap());
                    if g.i.right_pressed {
                        inspect = Some(i);
                    }
                    if g.clicked(tile) {
                        self.stage_drag = Some(Drag {
                            row,
                            action: Some(i),
                        });
                    }
                }
            }
            g.txt(
                r.x + 7.,
                r.bottom() - 22.,
                12.,
                c,
                MONO,
                format_args!("{:.0} m/s", group.dv),
            );
            g.right(
                plus.x - 7.,
                r.bottom() - 22.,
                12.,
                STEEL,
                MONO,
                format_args!("{:.0} kN", group.stage.thrust / 1000.),
            );
        }
        let mut selection = self.selected;
        if let Some(d) = self.stage_drag {
            if let Some(i) = d.action {
                hover = Some(i);
                if g.i.down {
                    let (x, y) = (g.mx - 21., g.my - 21.);
                    g.rounded(rect(x - 17., y - 17., 34., 34.), 5., 0x09141cdd);
                    model::icon(g, craft.part(i).unwrap(), x, y, 30.);
                }
            }
            hint = if d.action.is_some() {
                "Release over a stage"
            } else {
                "Release to swap stages"
            };
            if g.i.released {
                self.stage_drag = None;
                if let Some(to) = target {
                    if let Some(i) = d.action {
                        selection = Some(i);
                    }
                    if d.row != to {
                        edit = Some(match d.action {
                            Some(i) => craft.assign_stage(i, to),
                            None => craft.swap_stages(d.row, to),
                        });
                    }
                }
            }
        }
        g.center(
            rack.cx(),
            rack.bottom() - 23.,
            12.,
            if hover.is_some() { AMBER } else { WHITE },
            BOLD,
            hint,
        );
        if hover.is_some() {
            spatial::highlight(g, selection, hover);
        }
        self.selected = selection;
        if let Some(i) = inspect {
            self.open_part(g, i);
        }
        match edit {
            Some(Ok(next)) => {
                let report = next.check();
                self.commit(next, report, selection);
            }
            Some(Err(e)) => self.notify(e),
            None => {}
        }
        if enabled {
            self.stage_scroll = scroll;
        }
    }
}

#[test]
fn wrapped_stage_shows_one_total_and_keeps_draggable_icons() {
    use crate::platform::{Frame, test_input};
    let mut e = Editor::default();
    e.load_jets();
    let group = &e.report.groups[0];
    let expected = group.actions[COLUMNS];
    let dv = format!("{:.0} m/s", group.dv);
    let mut frame = Frame::default();
    let mut click = test_input();
    click.pressed = true;
    click.down = true;
    click.mx = 1162.;
    click.my = 713.;
    e.stages(&mut Canvas::new(&mut frame, &click), None);
    let labels = &frame.texts;
    assert_eq!(labels.iter().filter(|t| t.text == "00").count(), 1);
    assert_eq!(labels.iter().filter(|t| t.text == dv).count(), 1);
    assert!(matches!(e.stage_drag, Some(Drag {row:0, action:Some(id)}) if id==expected));
    click.down = false;
    click.pressed = false;
    click.released = true;
    e.stages(&mut Canvas::new(&mut frame, &click), None);
    assert_eq!(e.selected, Some(expected));
    assert_eq!(e.report.groups.len(), 1);
}
