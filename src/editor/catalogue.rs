//! The category rail, the visible rows and the number keys all use the
//! same order. Keep the picker separate from the controls below it.
use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Category {
    #[default]
    All,
    Command,
    Tanks,
    Engines,
    Coupling,
    Landing,
}

impl Category {
    const TABS: [Self; 6] = [
        Self::All,
        Self::Command,
        Self::Tanks,
        Self::Engines,
        Self::Coupling,
        Self::Landing,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::All => "All parts",
            Self::Command => "Command",
            Self::Tanks => "Fuel tanks",
            Self::Engines => "Engines",
            Self::Coupling => "Coupling",
            Self::Landing => "Landing",
        }
    }

    fn includes(self, part: Part) -> bool {
        self == Self::All
            || self
                == match part.spec().profile {
                    Profile::Module { .. } if part.chute() => Self::Landing,
                    _ if part.command() || part.spec().crew > 0 => Self::Command,
                    Profile::Module { .. }
                        if part.spec().crew == 0
                            && !part.spec().probe
                            && part.spec().torque == 0.
                            && part.spec().capacity == 0.
                            && part.spec().solar == 0.
                            && part.spec().generator == 0. =>
                    {
                        Self::Coupling
                    }
                    Profile::Pod | Profile::Module { .. } => Self::Command,
                    Profile::Tank { .. } => Self::Tanks,
                    Profile::Engine { .. } | Profile::Booster | Profile::Jet => Self::Engines,
                    Profile::Separator | Profile::Rail | Profile::Adapter { .. } => Self::Coupling,
                    Profile::Legs => Self::Landing,
                }
    }

    fn icon(self, g: &mut Canvas, r: Rect, c: Color) {
        let (x, y) = (r.cx(), r.cy());
        match self {
            Self::All => {
                for dx in [-10., 1.] {
                    for dy in [-10., 1.] {
                        bevel(g, rect(x + dx, y + dy, 9., 9.), 1., c, mix(c, BLACK, 0.25));
                    }
                }
            }
            Self::Command => {
                g.quad(
                    [
                        (x - 4., y - 9.),
                        (x + 4., y - 9.),
                        (x + 11., y + 8.),
                        (x - 11., y + 8.),
                    ],
                    [c; 4],
                );
                g.fill(rect(x - 5., y - 4., 10., 4.), BLACK);
                g.fill(rect(x - 11., y + 9., 22., 2.), c);
            }
            Self::Tanks => {
                g.rounded(rect(x - 8., y - 11., 16., 22.), 4., c);
                for dy in [-6., 4.] {
                    g.fill(rect(x - 8., y + dy, 16., 2.), BLACK);
                }
            }
            Self::Engines => {
                g.fill(rect(x - 9., y - 10., 18., 4.), c);
                g.quad(
                    [
                        (x - 4., y - 4.),
                        (x + 4., y - 4.),
                        (x + 10., y + 6.),
                        (x - 10., y + 6.),
                    ],
                    [c; 4],
                );
                for dx in [-5., 0., 5.] {
                    g.line((x + dx, y + 8.), (x + dx, y + 12.), 2., GOLD);
                }
            }
            Self::Coupling => {
                for dy in [-9., 5.] {
                    g.fill(rect(x - 11., y + dy, 22., 4.), c);
                }
                for dx in [-8., -1., 6.] {
                    g.line((x + dx, y + 3.), (x + dx + 3., y - 3.), 3., GOLD);
                }
            }
            Self::Landing => legs::icon(g, x, y, 12.),
        }
    }
}

fn tab(i: usize) -> Rect {
    rect(4., TOP + 49. + i as f32 * 49., 39., 45.)
}

fn bounds(h: f32) -> Rect {
    rect(0., TOP, LEFT, balance::Balance::bounds(h).y - TOP)
}

const COLUMNS: usize = 3;
const TOP_INSET: f32 = 49.;
const HELP: f32 = 30.;

fn rows(h: f32) -> usize {
    ((bounds(h).h - TOP_INSET - HELP) / 70.).floor().max(1.) as usize
}

pub(super) fn tile(h: f32, j: usize) -> Rect {
    let available = bounds(h).h - TOP_INSET - HELP;
    let pitch = (available / rows(h) as f32).min(77.);
    let width = (LEFT - 61.) / COLUMNS as f32;
    rect(
        50. + width * (j % COLUMNS) as f32,
        TOP + TOP_INSET + pitch * (j / COLUMNS) as f32,
        width - 4.,
        pitch - 4.,
    )
}

#[derive(Default)]
pub(super) struct Scroll {
    // Accumulate small trackpad deltas, but always show complete rows.
    row: f32,
    grab: Option<f32>,
}

impl Scroll {
    fn update(&mut self, g: &mut Canvas, count: usize) -> usize {
        let visible = rows(g.h);
        let total = count.div_ceil(COLUMNS);
        if total <= visible {
            *self = Self::default();
            return 0;
        }
        let limit = (total - visible) as f32;
        let top = tile(g.h, 0).y;
        let bottom = tile(g.h, visible * COLUMNS - 1).bottom();
        let track = rect(LEFT - 14., top, 13., bottom - top);
        let height = (track.h * visible as f32 / total as f32).max(24.);
        let travel = track.h - height;
        let thumb_y = |row: f32| top + travel * row.round() / limit;

        if g.over(bounds(g.h)) && self.grab.is_none() {
            self.row -= g.i.scroll;
        }
        self.row = self.row.clamp(0., limit);
        if g.clicked(track) {
            let offset = g.my - thumb_y(self.row);
            self.grab = Some(if (0. ..height).contains(&offset) {
                offset
            } else {
                height * 0.5
            });
        }
        if let Some(offset) = self.grab {
            self.row = ((g.my - top - offset) / travel).clamp(0., 1.) * limit;
            if !g.i.down || g.i.released {
                self.grab = None;
            }
        }
        let c = if g.over(track) || self.grab.is_some() {
            GOLD
        } else {
            STEEL
        };
        g.rounded(rect(track.x + 1., top, 9., track.h), 4., BLACK);
        g.rounded(rect(track.x + 2., thumb_y(self.row), 7., height), 3., c);
        self.row.round() as usize * COLUMNS
    }

    #[cfg(test)]
    pub(super) fn reveal(&mut self, h: f32, index: usize) -> Rect {
        let row = (index / COLUMNS + 1).saturating_sub(rows(h));
        self.row = row as f32;
        tile(h, index - row * COLUMNS)
    }
}

// Wrap longer names at a space when possible. The tooltip still shows
// the full part title, including for imported hardware.
fn part_icon(g: &mut Canvas, b: Rect, p: Part, color: Color) {
    let label: &str = &p.spec().label;
    let width = b.w - 5.;
    let measure = |s: &str| crate::platform::measure(s, 11., BOLD);
    let split = if measure(label) > width {
        label.split_once(' ')
    } else {
        None
    };
    let caption = if split.is_some() { 27. } else { 17. };
    let space = b.h - caption;
    // Imported icons already have transparent margins. Keep the shortcut
    // clear and use the remaining room above the caption.
    let size = if p.spec().model.is_empty() {
        space - 9.
    } else {
        space - 2.
    };
    model::icon(g, p, b.cx(), b.y + space * 0.5 + 2., size.min(b.w - 18.));
    let mut line = |s: &str, y| {
        let size = 11. * (width / measure(s)).min(1.);
        g.center(b.cx(), y - size * 0.6, size, color, BOLD, s);
    };
    if let Some((a, z)) = split {
        line(a, b.bottom() - 20.);
        line(z, b.bottom() - 9.);
    } else {
        line(label, b.bottom() - 10.);
    }
}

impl Editor {
    pub(super) fn catalogue(&mut self, g: &mut Canvas, parts: &[Part]) -> Option<(Part, f32)> {
        let r = bounds(g.h);
        let holding = self.grip.is_some();
        g.gradient(r, 0x40484fff, 0x272e34ff);
        g.fill(rect(0., r.y + 43., 47., r.h - 43.), 0x1c2126ff);
        g.fill(rect(r.right() - 2., r.y, 2., r.h), BLACK);
        let mut hint = None;
        for (i, category) in Category::TABS.into_iter().enumerate() {
            let b = tab(i);
            if g.clicked(b) {
                self.category = category;
                self.catalogue_scroll = Scroll::default();
            }
            if g.over(b) {
                hint = Some(category.name());
            }
        }
        for (i, category) in Category::TABS.into_iter().enumerate() {
            let b = tab(i);
            let selected = category == self.category;
            key(g, b, "", selected);
            if selected {
                g.fill(rect(b.x, b.y + 4., 3., b.h - 8.), MINT);
            }
            category.icon(
                g,
                b,
                if g.over(b) {
                    GOLD
                } else if selected {
                    MINT
                } else {
                    WHITE
                },
            );
        }

        let category = self.category;
        let parts = parts.iter().copied().filter(move |&p| category.includes(p));
        let count = parts.clone().count();
        let first = self.catalogue_scroll.update(g, count);
        let head = rect(0., TOP, LEFT, 43.);
        g.gradient(head, 0x47525aff, 0x343a40ff);
        g.fill(rect(0., head.bottom(), LEFT, 1.), BLACK);
        g.txt(14., head.y + 11., 16., WHITE, BOLD, self.category.name());
        let badge = rect(LEFT - 65., head.y + 9., 54., 25.);
        well(g, badge);
        g.center(
            badge.cx(),
            badge.y + 4.,
            13.,
            MINT,
            MONO,
            format_args!("{count:02}"),
        );

        // The scrollbar is outside the drop-to-delete area, even on a quick
        // click that begins and ends in a single frame.
        let picker = rect(47., r.y, r.w - 61., r.h);
        let discard = holding && g.over(picker) && self.catalogue_scroll.grab.is_none();
        if discard && g.i.pressed {
            self.discard_held();
        }
        let shortcuts = !holding
            && self.stage_drag.is_none()
            && self.handle.is_none()
            && !self.part_window.is_some_and(config::Window::dragging)
            && !g.hit(27);
        let mut tooltip = None;
        for (j, p) in parts.skip(first).take(rows(g.h) * COLUMNS).enumerate() {
            let b = tile(g.h, j);
            let hot = !holding && self.catalogue_scroll.grab.is_none() && g.over(b);
            let color = if hot { GOLD } else { WHITE };
            bevel(
                g,
                b,
                4.,
                if hot { GOLD } else { BLACK },
                if hot { GOLD } else { 0x555d63ff },
            );
            bevel(
                g,
                b.inset(1.),
                3.,
                if hot { 0x34404aff } else { 0x14191eff },
                0x293138ff,
            );
            part_icon(g, b, p, color);
            if let Some(&key) = SHORTCUTS.get(j) {
                g.txt(
                    b.x + 4.,
                    b.y + 3.,
                    10.,
                    if hot { GOLD } else { STEEL },
                    MONO,
                    key as char,
                );
                if shortcuts && g.hit(key) {
                    self.auto_add(p, control(g));
                }
            }
            if hot && g.i.pressed {
                self.tools.tool = Tool::Place;
                match self.craft.loose_part(p) {
                    Ok((craft, id)) => {
                        self.grip = Some(Grip::new(Source::New(p), craft, id, self.view))
                    }
                    Err(reason) => self.notify(reason),
                }
            }
            if hot && self.grip.is_none() {
                tooltip = Some((p, b.y));
            }
        }
        let help = rect(0., r.bottom() - HELP, LEFT, HELP);
        g.fill(help, if discard { 0x584027ff } else { 0x1c2126ff });
        let label = hint
            .or_else(|| self.balance.hint(g, &self.report))
            .unwrap_or_else(|| match self.grip.as_ref().map(|g| g.source) {
                Some(Source::Existing(_)) => "Click here to delete",
                Some(Source::New(_)) => "Click here to cancel",
                None => "Click to pick up",
            });
        g.center(
            help.cx(),
            help.y + 7.,
            12.,
            if discard { AMBER } else { STEEL },
            BOLD,
            label,
        );
        tooltip
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};
    use astral_explorers::craft::stock::{Core, Tank};

    fn press(e: &mut Editor, r: Rect) {
        let input = Input {
            mx: r.cx(),
            my: r.cy(),
            pressed: true,
            released: true,
            ..test_input()
        };
        e.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.);
    }

    fn draw_list(e: &mut Editor, parts: &[Part], input: &Input) -> Option<Part> {
        let mut frame = Frame::default();
        e.catalogue(&mut Canvas::new(&mut frame, input), parts)
            .map(|(part, _)| part)
    }

    #[test]
    fn wheel_moves_one_row_and_keys_and_clicks_follow_the_shown_part() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        let mut parts = [Tank; 40];
        parts[3] = Core;
        let b = tile(test_input().height, 0);
        let mut input = Input {
            mx: b.cx(),
            my: b.cy(),
            scroll: -1.,
            ..test_input()
        };
        input.hits[b'1' as usize] = 1;
        assert_eq!(draw_list(&mut e, &parts, &input), Some(Core));
        assert_eq!(e.craft.part(0), Some(Core));

        input.hits.fill(0);
        input.scroll = 0.;
        input.pressed = true;
        draw_list(&mut e, &parts, &input);
        assert!(matches!(e.grip.unwrap().source, Source::New(p) if p == Core));
    }

    #[test]
    fn scroll_stops_at_partial_last_row_and_clamps_after_a_resize() {
        let mut e = Editor::default();
        let mut parts = [Tank; 40];
        parts[39] = Core;
        let mut input = test_input();
        let b = tile(input.height, (rows(input.height) - 1) * COLUMNS);
        input.my = b.cy();
        input.mx = LEFT + 20.;
        input.scroll = -100.;
        draw_list(&mut e, &parts, &input);
        assert_eq!(e.catalogue_scroll.row, 0.);
        input.mx = b.cx();
        assert_eq!(draw_list(&mut e, &parts, &input), Some(Core));
        input.mx = tile(input.height, 1).cx();
        assert_eq!(draw_list(&mut e, &parts, &input), None);
        input.height = 1458.;
        draw_list(&mut e, &parts, &input);
        assert_eq!(e.catalogue_scroll.row, 0.);
    }

    #[test]
    fn dragging_the_scrollbar_cannot_discard_a_part() {
        let mut e = Editor::default();
        let craft = e.craft.clone();
        e.pick_up(8, false);
        let mut input = Input {
            mx: LEFT - 8.,
            my: TOP + TOP_INSET + 6.,
            pressed: true,
            down: true,
            ..test_input()
        };
        let parts = [Tank; 61];
        draw_list(&mut e, &parts, &input);
        assert!(e.catalogue_scroll.grab.is_some());
        input.pressed = false;
        input.my = input.height;
        input.down = false;
        input.released = true;
        draw_list(&mut e, &parts, &input);
        assert!(e.catalogue_scroll.grab.is_none());
        assert_eq!(
            e.catalogue_scroll.row as usize,
            parts.len().div_ceil(COLUMNS) - rows(input.height)
        );
        assert!(e.grip.is_some());
        assert_eq!(e.craft, craft);
        assert!(e.undo.is_empty());
    }

    #[test]
    fn filters_use_the_visible_shortcuts_and_are_safe_while_holding_a_part() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        e.catalogue_scroll.row = 1.;
        press(&mut e, tab(2));
        assert_eq!(e.catalogue_scroll.row, 0.);
        assert!(e.category == Category::Tanks);
        let mut input = test_input();
        input.hits[b'1' as usize] = 1;
        e.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.);
        assert_eq!(e.craft.part(0), Some(Tank));
        press(&mut e, tile(input.height, 1));
        press(&mut e, tab(0));
        assert!(e.category == Category::All);
        assert!(matches!(e.grip.unwrap().source, Source::New(p) if p == Core));
        assert_eq!(e.craft.count(), 1);
    }

    #[test]
    fn the_last_full_row_clears_the_controls_and_each_part_has_one_category() {
        for h in [850., 1020., 1458.] {
            let last = tile(h, rows(h) * COLUMNS - 1);
            assert!(last.bottom() <= bounds(h).bottom() - 30.);
            assert!(last.right() < LEFT);
        }
        for &p in craft::parts() {
            assert_eq!(
                Category::TABS[1..]
                    .iter()
                    .filter(|tab| tab.includes(p))
                    .count(),
                1
            );
        }
    }
}
