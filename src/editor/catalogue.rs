//! The category rail, the visible page and the number keys all use the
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

    pub(super) fn tiles(self, parts: &[Part], page: usize) -> impl Iterator<Item = (usize, Part)> {
        parts
            .iter()
            .copied()
            .filter(move |&p| self.includes(p))
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .enumerate()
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

pub(super) fn tile(h: f32, j: usize) -> Rect {
    let pitch = ((bounds(h).h - 82.) / (PAGE_SIZE / 2) as f32).min(116.);
    let width = (LEFT - 56.) / 2.;
    rect(
        50. + width * (j % 2) as f32,
        TOP + 49. + pitch * (j / 2) as f32,
        width - 4.,
        pitch - 5.,
    )
}

impl Editor {
    pub(super) fn catalogue(&mut self, g: &mut Canvas, parts: &[Part]) -> Option<(Part, f32)> {
        let r = bounds(g.h);
        let holding = self.grip.is_some();
        let picker = rect(47., r.y, r.w - 47., r.h);
        let discard = holding && g.over(picker);
        if discard && g.i.pressed {
            self.discard_held();
        }

        g.gradient(r, 0x40484fff, 0x272e34ff);
        g.fill(rect(0., r.y + 43., 47., r.h - 43.), 0x1c2126ff);
        g.fill(rect(r.right() - 2., r.y, 2., r.h), BLACK);
        let mut hint = None;
        for (i, category) in Category::TABS.into_iter().enumerate() {
            let b = tab(i);
            if g.clicked(b) {
                self.category = category;
                self.catalogue_page = 0;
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

        let count = parts
            .iter()
            .filter(|&&part| self.category.includes(part))
            .count();
        let pages = count.div_ceil(PAGE_SIZE);
        let head = rect(0., TOP, LEFT, 43.);
        g.gradient(head, 0x47525aff, 0x343a40ff);
        g.fill(rect(0., head.bottom(), LEFT, 1.), BLACK);
        g.txt(14., head.y + 11., 16., WHITE, BOLD, self.category.name());
        if pages > 1 {
            let x = head.right() - 63.;
            let prev = rect(x - 50., head.y + 7., 29., 29.);
            let next = rect(x + 21., head.y + 7., 29., 29.);
            if key(g, prev, "<", false) && !holding {
                self.catalogue_page = (self.catalogue_page + pages - 1) % pages;
            }
            if key(g, next, ">", false) && !holding {
                self.catalogue_page = (self.catalogue_page + 1) % pages;
            }
            g.center(
                x,
                head.y + 14.,
                12.,
                WHITE,
                MONO,
                format_args!("{}/{pages}", self.catalogue_page + 1),
            );
        } else {
            let badge = rect(LEFT - 53., head.y + 9., 42., 25.);
            well(g, badge);
            g.center(
                badge.cx(),
                badge.y + 4.,
                13.,
                MINT,
                MONO,
                format_args!("{count:02}"),
            );
        }

        let mut tooltip = None;
        for (j, p) in self.category.tiles(parts, self.catalogue_page) {
            let b = tile(g.h, j);
            let hot = !holding && g.over(b);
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
            let size = (b.h - 31.).min(b.w - 18.);
            model::icon(g, p, b.cx(), b.y + (b.h - 18.) * 0.5, size);
            g.txt(
                b.x + 6.,
                b.y + 5.,
                11.,
                if hot { GOLD } else { STEEL },
                MONO,
                SHORTCUTS[j] as char,
            );
            g.center(b.cx(), b.bottom() - 20., 12., color, BOLD, p.spec().label);
            if hot && g.i.pressed {
                self.tools.tool = Tool::Place;
                match self.craft.loose_part(p) {
                    Ok((craft, id)) => self.grip = Some(Grip::new(Source::New(p), craft, id)),
                    Err(reason) => self.notify(reason),
                }
            }
            if hot && self.grip.is_none() {
                tooltip = Some((p, b.y));
            }
        }
        let help = rect(0., r.bottom() - 30., LEFT, 30.);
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

    #[test]
    fn filters_use_the_visible_shortcuts_and_are_safe_while_holding_a_part() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        e.catalogue_page = 1;
        press(&mut e, tab(2));
        assert_eq!(e.catalogue_page, 0);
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
            let last = tile(h, PAGE_SIZE - 1);
            assert!(last.bottom() <= bounds(h).bottom() - 30.);
            assert!(last.right() < LEFT);
        }
        for p in PARTS {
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
