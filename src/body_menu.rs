//! Pick the nearest rendered sphere, even when zoom places its center off screen.
use super::*;
use map_camera::Projection;

#[derive(Clone, Copy)]
pub(super) struct BodyMenu {
    body: Body,
    anchor: Point,
    pub bounds: Rect,
}

impl BodyMenu {
    fn new(body: Body, anchor: Point, area: Rect) -> Self {
        let x = (anchor.0 + 12.).clamp(area.x + 40., area.right() - 144.);
        let y = (anchor.1 + 8.).clamp(area.y, area.bottom() - 67.);
        Self {
            body,
            anchor,
            bounds: rect(x, y, 140., 65.),
        }
    }

    fn button(self) -> Rect {
        rect(self.bounds.x + 6., self.bounds.y + 28., 128., 31.)
    }

    pub fn draw(self, g: &mut Canvas) {
        let r = self.bounds;
        panel(g, r);
        g.txt(
            r.x + 12.,
            r.y + 8.,
            12.,
            ORBIT,
            BOLD,
            match self.body {
                Body::Vale => "VALE",
                Body::Lune => "LUNE",
            },
        );
        key(g, self.button(), "Focus View", false);
    }
}

impl Chart {
    pub(crate) fn dismiss_body_menu(&mut self) -> bool {
        self.body_menu.take().is_some()
    }

    /// Leave the initial right press available for orbiting the camera.
    /// Mask left clicks through a popup before the trajectory editor sees them.
    pub(super) fn body_input(
        &mut self,
        g: &mut Canvas,
        area: Rect,
        map: &Projection,
        frame: Reference,
    ) -> Option<Body> {
        let cursor = (g.mx, g.my);
        if g.i.right_pressed {
            self.body_menu = None;
            if !map.overview()
                && g.over(area)
                && !(self.planner.active()
                    && (g.over(node_controls::PANEL) || g.over(planner::FOCUS_BUTTON)))
                && self.planner.pressed_node(g, area, map).is_none()
                && let Some(body) = map.pick_body(cursor, frame.rendered(self.focus))
            {
                self.body_menu = Some(BodyMenu::new(body, cursor, area));
            }
            return None;
        }
        let menu = self.body_menu?;
        if g.i.scroll != 0.
            || g.i.right_down && distance_sq(menu.anchor, cursor) > 16.
            || map.overview()
        {
            self.body_menu = None;
            return None;
        }
        if g.i.pressed {
            self.body_menu = None;
            let selected = g.over(menu.button());
            if selected || g.over(area) {
                (g.mx, g.my) = (-1000., -1000.);
            }
            return selected.then_some(menu.body);
        }
        if g.over(menu.bounds) {
            (g.mx, g.my) = (-1000., -1000.);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};
    use astral_explorers::craft::Craft;

    fn area() -> Rect {
        rect(210., 105., 925., 500.)
    }

    fn draw(chart: &mut Chart, f: &Flight, input: Input) -> Frame {
        let mut output = Frame::default();
        chart.draw(&mut Canvas::new(&mut output, &input), f, false);
        output
    }

    #[test]
    fn self_tracks_an_accelerating_craft_after_zoom_and_rotation() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.set_autopilot(true);
        f.launch();
        let mut chart = Chart::default();
        assert!(chart.focus == Focus::Craft);
        chart.camera.set_view(48., 35., 4.);
        let mut scale = None;
        for _ in 0..3 {
            let initial = f.vel;
            f.step(10.);
            assert!(f.under_thrust() && (f.vel - initial).len() > 1.);
            let frame = Reference::new(&f, chart.focus);
            let map = chart
                .camera
                .view(area(), chart.focus, frame, &f, &[], false);
            let ship = map.project(frame.position(f.sample())).unwrap();
            assert_eq!(ship, (area().cx(), area().cy()));
            assert_eq!(*scale.get_or_insert(map.scale), map.scale);
        }
    }

    #[test]
    fn right_click_focuses_either_body_and_drag_cancels_the_menu() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let mut chart = Chart::default();
        for body in [Body::Vale, Body::Lune] {
            chart.select_focus(Focus::System);
            let frame = Reference::new(&f, chart.focus);
            let map = chart
                .camera
                .view(area(), chart.focus, frame, &f, &[], false);
            let (mx, my) = map.project(frame.center(body)).unwrap();
            let open = |chart: &mut Chart| {
                draw(
                    chart,
                    &f,
                    Input {
                        mx,
                        my,
                        right_pressed: true,
                        right_down: true,
                        ..test_input()
                    },
                )
            };
            open(&mut chart);
            assert_eq!(chart.body_menu.unwrap().body, body);
            draw(
                &mut chart,
                &f,
                Input {
                    mx: mx + 15.,
                    my,
                    right_down: true,
                    ..test_input()
                },
            );
            assert!(chart.body_menu.is_none());
            draw(&mut chart, &f, test_input());
            chart.camera = MapCamera::default();
            let output = open(&mut chart);
            let button = output
                .texts
                .iter()
                .find(|t| t.text == "Focus View")
                .unwrap();
            draw(
                &mut chart,
                &f,
                Input {
                    mx: button.x + 6.,
                    my: button.y + 5.,
                    pressed: true,
                    down: true,
                    ..test_input()
                },
            );
            assert!(chart.focus == Focus::Body(body));
            assert!(chart.body_menu.is_none() && !chart.planner.active());
            chart.follow_craft();
            assert!(chart.focus == Focus::Craft);
        }
    }
}
