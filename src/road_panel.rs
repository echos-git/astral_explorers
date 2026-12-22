//! Instruments sample the accepted step. A wheel in the air reads
//! zero support even with its drive motor running.
use super::{Choice, Display, Lane, Pedal};
use crate::draw::*;
use klone::flight::road::MountState;

const LIT: Color = 0x7df8bdff;
const SHADE: Color = 0x576879ff;

pub(super) fn hud(g: &mut Canvas, v: &Display, lane: Lane) -> bool {
    let d = &v.data;
    let pod = rect(14., 12., 273., 66.);
    panel(g, pod);
    lamp(g, 34., 33., if v.suspended { GOLD } else { LIT });
    g.txt(49., 23., 14., WHITE, BOLD, "TEST TRACK");
    g.txt(149., 23., 14., GOLD, BOLD, lane.title());
    let clock = d.time as u64;
    g.txt(
        29.,
        46.,
        14.,
        MUTED,
        MONO,
        format_args!("T+ {:02}:{:02}", clock / 60, clock % 60),
    );
    g.txt(
        151.,
        46.,
        14.,
        WHITE,
        MONO,
        format_args!("{:>7.1} m", d.distance),
    );

    let menu = rect(g.w - 136., 14., 120., 42.);
    let open = key(g, menu, "ESC   Menu", false);
    let y = g.h - 150.;
    panel(g, rect(14., y, 326., 136.));
    g.txt(29., y + 11., 13., WHITE, BOLD, "SUSPENSION");
    g.txt(140., y + 11., 12., MUTED, MONO, "TRAVEL");
    g.txt(214., y + 11., 12., MUTED, MONO, "LOAD");
    g.txt(263., y + 11., 11., MUTED, MONO, "SLIP m/s");
    well(g, rect(24., y + 31., 306., 94.));
    for (i, wheel) in d.wheels.iter().enumerate() {
        let row = y + 38. + i as f32 * 21.;
        let color = if matches!(wheel.mount, MountState::Disabled | MountState::Detached) {
            RED
        } else if wheel.mount == MountState::Bent {
            GOLD
        } else if wheel.support < 1. {
            DIM
        } else if wheel.slip > 0.25 {
            GOLD
        } else {
            LIT
        };
        g.txt(33., row, 13., color, MONO, ["FL", "FR", "RL", "RR"][i]);
        if wheel.mount == MountState::Detached {
            g.txt(60., row, 13., RED, MONO, "DETACHED");
            g.txt(
                193.,
                row,
                13.,
                MUTED,
                MONO,
                format_args!("peak {:>4.1}x", wheel.peak),
            );
            continue;
        }
        if wheel.mount == MountState::Disabled {
            g.txt(60., row, 13., RED, MONO, "DRIVE OUT");
        } else if wheel.mount == MountState::Bent {
            g.txt(60., row, 13., GOLD, MONO, "BENT");
        } else {
            let x = 96.;
            g.fill(rect(x - 36., row + 4., 72., 7.), 0x344551ff);
            g.fill(rect(x, row + 1., 1., 13.), SHADE);
            let travel = (wheel.stroke as f32 * 360.).clamp(-36., 36.);
            g.fill(rect(x + travel.min(0.), row + 5., travel.abs(), 5.), color);
            g.fill(rect(x + travel - 1., row + 2., 3., 11.), WHITE);
        }
        g.txt(
            139.,
            row,
            13.,
            WHITE,
            MONO,
            format_args!("{:>+4.0}mm", wheel.stroke * 1000.),
        );
        g.txt(
            201.,
            row,
            13.,
            color,
            MONO,
            format_args!("{:>5.0}N", wheel.support.min(99999.)),
        );
        g.txt(
            273.,
            row,
            13.,
            color,
            MONO,
            format_args!("{:>5.2}", wheel.slip),
        );
    }

    let x = g.w * 0.5;
    let bottom = g.h - 14.;
    let box_r = rect(x - 149., bottom - 112., 298., 112.);
    panel(g, box_r);
    well(g, rect(x - 137., bottom - 101., 274., 70.));
    let pedal = match v.control.pedal {
        Pedal::Coast => "COAST",
        Pedal::Brake => "BRAKE",
        Pedal::Forward => "DRIVE",
        Pedal::Reverse => "REVERSE",
        Pedal::Crawl => "CRAWL",
    };
    let powered = match v.control.pedal {
        Pedal::Brake => RED,
        Pedal::Coast => MUTED,
        Pedal::Crawl => GOLD,
        _ => LIT,
    };
    g.center(x - 85., bottom - 85., 14., powered, BOLD, pedal);
    for side in [-1., 1.] {
        let c = if v.control.steering as f32 == -side {
            LIT
        } else {
            SHADE
        };
        let xx = x - 85. + 20. * side;
        g.triangle(
            (xx + 10. * side, bottom - 54.),
            (xx, bottom - 60.),
            (xx, bottom - 48.),
            c,
        );
        g.line((xx, bottom - 54.), (xx - side * 9., bottom - 54.), 3., c);
    }
    g.center(
        x + 14.,
        bottom - 93.,
        37.,
        LIT,
        MONO,
        format_args!("{:.2}", if d.speed.abs() < 0.005 { 0. } else { d.speed }),
    );
    g.txt(x + 86., bottom - 74., 15., MUTED, BOLD, "m/s");
    g.center(
        x - 69.,
        bottom - 26.,
        13.,
        WHITE,
        MONO,
        format_args!("{:+.2} kW", d.power * 0.001),
    );
    g.center(
        x + 67.,
        bottom - 26.,
        13.,
        WHITE,
        MONO,
        format_args!("{:.2} kJ", d.motor_work * 0.001),
    );

    let x = g.w - 270.;
    panel(g, rect(x, y + 8., 256., 128.));
    for (i, (keys, caption)) in [
        ("W / S", "Drive / reverse"),
        ("A / D", "Steer"),
        ("SPACE", "Brake"),
        ("C", "Crawl at 1 m/s"),
        ("F", "Recenter camera"),
    ]
    .iter()
    .enumerate()
    {
        let top = y + 19. + 21. * i as f32;
        g.txt(x + 17., top, 13., GOLD, MONO, keys);
        g.txt(x + 90., top, 14., WHITE, NORMAL, caption);
    }
    open
}

pub(super) fn menu(g: &mut Canvas, blocked: bool) -> Option<Choice> {
    g.fill(rect(0., 0., g.w, g.h), 0x08111b8c);
    let x = g.w * 0.5;
    let y = g.h * 0.5 - 204.;
    panel(g, rect(x - 183., y, 366., 408.));
    g.center(x, y + 19., 22., WHITE, BOLD, "Test track");
    if blocked {
        g.center(
            x,
            y + 60.,
            14.,
            GOLD,
            BOLD,
            "Contact unresolved. Choose a new run.",
        );
    } else if key(g, rect(x - 150., y + 60., 300., 43.), "Resume", true) {
        return Some(Choice::Continue);
    }
    g.center(x, y + 123., 13., MUTED, BOLD, "START A NEW RUN");
    for (i, lane) in [Lane::Steps, Lane::Ramp, Lane::Slick]
        .into_iter()
        .enumerate()
    {
        let top = y + 148. + 54. * i as f32;
        if key(g, rect(x - 150., top, 300., 42.), lane.title(), false) {
            return Some(Choice::Restart(lane));
        }
    }
    if key(
        g,
        rect(x - 150., y + 340., 300., 43.),
        "Return to assembly",
        false,
    ) {
        return Some(Choice::Bay);
    }
    None
}
