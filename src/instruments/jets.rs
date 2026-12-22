//! Jet indications are based on the last accepted allocation. They show
//! the residual *before* reaction wheels and aerodynamic control take over.
use super::*;
use astral_explorers::control::Priority;

pub(super) fn bounds(width: f32) -> Rect {
    rect(width - 264., 101., 272., 132.)
}

impl Mission {
    pub(super) fn jets(&mut self, g: &mut Canvas, enabled: bool) {
        let f = &self.run.sim;
        let r = bounds(g.w);
        let (x, y) = (r.x, r.y);
        panel(g, r);
        let switch = key(g, rect(x + 10., y + 9., 84., 30.), "RCS   R", f.rcs());
        let priority = key(
            g,
            rect(x + 99., y + 9., 155., 30.),
            match f.rcs_priority() {
                Priority::Attitude => "ATTITUDE FIRST   Y",
                Priority::Translation => "MOVE FIRST   Y",
            },
            false,
        );
        let axes = f.translation();
        for (i, (title, axis, a, b)) in [
            ("AXIAL", axes.y, "I", "K"),
            ("SIDE", -axes.x, "J", "L"),
            ("VERT", axes.z, "U", "O"),
        ]
        .into_iter()
        .enumerate()
        {
            let left = x + 10. + 83. * i as f32;
            well(g, rect(left, y + 43., 78., 25.));
            g.txt(left + 7., y + 50., 10., SILVER, BOLD, title);
            for (col, active, label) in [(0., axis > 0., a), (1., axis < 0., b)] {
                let px = left + 39. + col * 18.;
                if active {
                    g.fill(rect(px, y + 47., 16., 17.), AMBER);
                }
                g.center(
                    px + 8.,
                    y + 48.,
                    12.,
                    if active { NIGHT } else { MINT },
                    MONO,
                    label,
                );
            }
        }
        well(g, rect(x + 10., y + 72., 244., 51.));
        let jets = f.rcs_allocation().unwrap_or_default();
        let force = jets.residual.force.len();
        let turn = jets.residual.torque.len();
        let (label, tint) = if !f.rcs() {
            ("DISARMED", DIM)
        } else if jets.exhausted {
            ("SOLVER LIMIT", RED)
        } else if force > 1. || turn > 1. {
            ("JET LIMIT", AMBER)
        } else if jets.flow > 0. {
            ("FIRING", LAMP)
        } else {
            ("READY", MINT)
        };
        lamp(g, x + 23., y + 86., tint);
        g.txt(x + 35., y + 80., 11., tint, BOLD, label);
        g.right(
            x + 244.,
            y + 78.,
            13.,
            MINT,
            MONO,
            format_args!("{:.2} kg/s", jets.flow),
        );
        g.fill(rect(x + 17., y + 97., 230., 1.), 0x86c4ce39);
        g.txt(x + 18., y + 104., 10., SILVER, BOLD, "UNMET");
        g.right(
            x + 143.,
            y + 103.,
            12.,
            if force > 1. { AMBER } else { SILVER },
            MONO,
            format_args!("{:.2} kN", force * 0.001),
        );
        g.right(
            x + 244.,
            y + 103.,
            12.,
            if turn > 1. { AMBER } else { SILVER },
            MONO,
            format_args!("{:.2} kNm", turn * 0.001),
        );
        if enabled {
            if switch {
                self.command(Command::Rcs);
            } else if priority {
                self.command(Command::Priority);
            }
        }
    }
}
