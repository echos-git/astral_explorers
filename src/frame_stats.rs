//! Measure actual render callback cadence separately from the fixed physics
//! clock. Neither time warp nor pausing changes the display clock.
use crate::draw::*;
use std::time::{Duration, Instant};

const WINDOW: usize = 120;

pub(crate) struct FrameStats {
    last: Option<Instant>,
    samples_ms: [f32; WINDOW],
    next: usize,
    len: usize,
    since_refresh_ms: f32,
    readout: [f32; 4],
    step_time: Duration,
    steps: u64,
    step_ms: Option<f32>,
}

impl FrameStats {
    pub fn new() -> Self {
        Self {
            last: None,
            samples_ms: [0.; WINDOW],
            next: 0,
            len: 0,
            since_refresh_ms: 0.,
            readout: [0.; 4],
            step_time: Duration::ZERO,
            steps: 0,
            step_ms: None,
        }
    }

    pub fn record_steps(&mut self, count: u64, elapsed: Duration) {
        self.step_time += elapsed;
        self.steps += count;
    }

    pub fn sample(&mut self, now: Instant) {
        let Some(last) = self.last.replace(now) else {
            return;
        };
        let ms = (now - last).as_secs_f32() * 1000.;
        if ms == 0. {
            return;
        }
        self.samples_ms[self.next] = ms;
        self.next = (self.next + 1) % WINDOW;
        self.len = (self.len + 1).min(WINDOW);
        self.since_refresh_ms += ms;
        if self.len > 1 && self.since_refresh_ms < 250. {
            return;
        }
        self.since_refresh_ms = 0.;
        // Count actual simulation steps, including catch-up ticks.
        self.step_ms =
            (self.steps > 0).then(|| self.step_time.as_secs_f32() * 1000. / self.steps as f32);
        self.steps = 0;
        self.step_time = Duration::ZERO;

        // Sort a copy so the next sample still replaces the oldest one.
        let mut sorted = self.samples_ms;
        let times = &mut sorted[..self.len];
        times.sort_unstable_by(f32::total_cmp);
        let mean = times.iter().sum::<f32>() / self.len as f32;
        let percentile = |p: usize| times[(self.len * p).div_ceil(100) - 1];
        self.readout = [mean, percentile(95), percentile(99), percentile(100)];
    }

    pub fn draw(&self, g: &mut Canvas) {
        self.draw_at(g, 0.);
    }

    pub fn draw_at(&self, g: &mut Canvas, top: f32) {
        // Between the warp clock and altimeter even at the minimum HUD width.
        let x = 269.;
        let mint = 0xa8ffd0ff;
        panel(g, rect(x, top - 10., 223., 92.));
        well(g, rect(x + 8., top + 7., 207., 68.));
        g.center(x + 48., top + 11., 10., GOLD, BOLD, "FPS");
        g.fill(rect(x + 86., top + 15., 1., 52.), 0x86c4ce39);
        if self.len > 0 {
            let fps = 1000. / self.readout[0];
            g.center(
                x + 48.,
                top + 21.,
                19.,
                mint,
                MONO,
                format_args!("{fps:.1}"),
            );
        } else {
            g.center(x + 48., top + 21., 19., DIM, MONO, "--");
        }
        g.center(x + 48., top + 43., 10., MUTED, BOLD, "PHYS STEP");
        if let Some(ms) = self.step_ms {
            g.center(
                x + 48.,
                top + 56.,
                12.,
                mint,
                MONO,
                format_args!("{ms:.3} ms"),
            );
        } else {
            g.center(x + 48., top + 56., 12., DIM, MONO, "--");
        }
        for (i, label) in ["AVG", "P95", "P99", "MAX"].into_iter().enumerate() {
            let y = top + 11. + i as f32 * 15.;
            g.txt(x + 96., y + 1., 10., MUTED, BOLD, label);
            if self.len > 0 {
                let ms = self.readout[i];
                g.right(x + 206., y, 12., mint, MONO, format_args!("{ms:.2} ms"));
            } else {
                g.right(x + 206., y, 12., DIM, MONO, "--");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Game,
        platform::{Frame, test_input},
    };

    #[test]
    fn frame_times_include_stalls_then_expire_in_arrival_order() {
        let mut stats = FrameStats::new();
        let mut now = Instant::now();
        stats.sample(now);
        stats.sample(now);
        assert_eq!(stats.len, 0);
        for ms in [10; 94].into_iter().chain([20; 4]).chain([150, 300]) {
            now += Duration::from_millis(ms);
            stats.sample(now);
        }
        assert_eq!(stats.readout, [14.7, 20., 150., 300.]);
        let mut frame = Frame::default();
        stats.draw(&mut Canvas::new(&mut frame, &test_input()));
        assert!(frame.texts.iter().any(|t| t.text == "68.0"));

        for _ in 0..150 {
            now += Duration::from_millis(16);
            stats.sample(now);
        }
        assert_eq!(stats.readout, [16.; 4]);
    }

    #[test]
    fn physics_time_is_per_step_and_clears_when_idle() {
        let mut stats = FrameStats::new();
        let start = Instant::now();
        stats.sample(start);
        stats.record_steps(1, Duration::from_micros(100));
        stats.record_steps(1, Duration::from_micros(400));
        stats.sample(start + Duration::from_millis(33));
        assert_eq!(stats.step_ms, Some(0.25));
        stats.sample(start + Duration::from_millis(300));
        assert_eq!(stats.step_ms, None);
    }

    #[test]
    fn menu_toggles_stats_without_resuming_or_resetting_flight() {
        let mut game = Game::default();
        game.launch();
        let mut escape = test_input();
        escape.hits[27] = 1;
        let mut toggle = test_input();
        toggle.pressed = true;
        toggle.mx = toggle.width * 0.5 + 87.;
        let mut frame = Frame::default();
        let has = |frame: &Frame, label: &str| {
            frame.texts[..frame.active_labels]
                .iter()
                .any(|t| t.text == label)
        };
        game.render(&escape, &mut frame);
        assert!(has(&frame, "OFF") && !has(&frame, "FPS"));
        let button = frame.texts[..frame.active_labels]
            .iter()
            .find(|label| label.text == "DEBUG FRAME STATS   F")
            .unwrap();
        toggle.my = button.y + button.size * 0.5;
        game.render(&toggle, &mut frame);
        assert!(has(&frame, "ON") && has(&frame, "FLIGHT MENU"));
        assert!(has(&frame, "FPS") && has(&frame, "P99"));
        game.render(&escape, &mut frame);
        assert!(has(&frame, "PHYS STEP") && !has(&frame, "FLIGHT MENU"));

        game.launch();
        assert!(game.frame_stats.as_ref().unwrap().last.is_none());
        let mut ignite = test_input();
        ignite.hits[b' ' as usize] = 1;
        ignite.dt = 0.05;
        game.render(&ignite, &mut frame);
        assert_eq!(game.frame_stats.as_ref().unwrap().steps, 3);
        let time = game.mission().run.sim.time;
        let mut map = test_input();
        map.hits[b'M' as usize] = 1;
        map.hits[b'P' as usize] = 1;
        game.render(&map, &mut frame);
        assert!(has(&frame, "ORBITAL MAP") && has(&frame, "P99"));
        game.render(&escape, &mut frame);
        let mut shortcut = test_input();
        shortcut.hits[b'F' as usize] = 1;
        game.render(&shortcut, &mut frame);
        assert!(has(&frame, "OFF") && !has(&frame, "FPS"));
        game.render(&escape, &mut frame);
        assert!(has(&frame, "ORBITAL MAP") && !has(&frame, "P99"));
        assert_eq!(game.mission().run.sim.time, time);
    }
}
