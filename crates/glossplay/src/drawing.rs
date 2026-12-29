use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

#[derive(Default)]
pub struct Drawing {
    pub enabled: bool,
    frame: Option<i64>,
    lines: Vec<Vec<Pos2>>,
    dragging: bool,
    pointer: Option<Pointer>,
}

impl Drawing {
    pub fn visible(&self) -> bool {
        self.enabled || !self.lines.is_empty()
    }

    pub fn sync(&mut self, paused: bool, pos: i64) {
        if !paused || self.frame.is_some_and(|p| p != pos) {
            self.lines.clear();
            self.dragging = false;
            self.frame = None;
        } else if !self.lines.is_empty() {
            self.frame = Some(pos);
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        stage: Rect,
        canvas: Rect,
        aspect: Option<f64>,
        live: bool,
    ) -> bool {
        if !canvas.is_positive() {
            return false;
        }
        let mut started = false;
        // Anchor points to the picture, including when the sidebar changes the letterboxing.
        let picture = match aspect.filter(|a| a.is_finite() && *a > 0.0) {
            Some(a) => {
                let width = stage.width().min(stage.height() * a as f32);
                Rect::from_center_size(stage.center(), vec2(width, width / a as f32))
            }
            None => stage,
        };
        let transform = egui::emath::RectTransform::from_to(
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            picture,
        );
        let mut tip = None;
        if self.enabled && live {
            let response = ui
                .interact(canvas, egui::Id::unique("drawing"), Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::None);
            tip = response.hover_pos().filter(|p| canvas.contains(*p));
            // Keep intermediate samples even if several pointer moves arrive in one frame.
            ui.input(|input| {
                for event in &input.events {
                    let (p, end) = match *event {
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            ..
                        } => {
                            if pressed {
                                self.dragging = canvas.contains(pos)
                                    && (response.is_pointer_button_down_on() || response.clicked());
                                if self.dragging {
                                    started = true;
                                    self.lines.push(Vec::new());
                                }
                            }
                            (pos, !pressed)
                        }
                        egui::Event::PointerMoved(pos) => (pos, false),
                        _ => continue,
                    };
                    self.dragging &= canvas.contains(p);
                    if self.dragging
                        && let Some(line) = self.lines.last_mut()
                    {
                        let point = transform.inverse() * p;
                        if line.last() != Some(&point) {
                            line.push(point);
                        }
                    }
                    self.dragging &= !end;
                }
                self.dragging &= input.pointer.primary_down();
            });
        } else {
            self.dragging = false;
        }
        let painter = ui.painter_at(canvas);
        for line in &self.lines {
            let points: Vec<_> = line.iter().map(|p| transform * *p).collect();
            for (width, color) in [(5., Color32::from_black_alpha(160)), (3., Color32::YELLOW)] {
                if points.len() == 1 {
                    painter.circle_filled(points[0], width / 2., color);
                } else if !points.is_empty() {
                    painter.add(egui::Shape::line(points.clone(), Stroke::new(width, color)));
                }
            }
        }
        if let Some(tip) = tip {
            let pointer = self.pointer.get_or_insert_with(|| Pointer::new(tip));
            let dt = ui.input(|i| i.stable_dt);
            if pointer.follow(tip, dt) {
                ui.ctx().request_repaint();
            }
            pointer.paint(&painter, tip, canvas);
        } else {
            self.pointer = None;
        }
        started
    }
}

struct Pointer {
    anchor: Pos2,
    tilt: f32,
    target: f32,
}

impl Pointer {
    fn new(tip: Pos2) -> Self {
        Self {
            anchor: tip,
            tilt: 0.78,
            target: 0.78,
        }
    }

    fn follow(&mut self, tip: Pos2, dt: f32) -> bool {
        // Ignore small corrections and keep the last approach angle at rest.
        let dy = tip.y - self.anchor.y;
        if dy.abs() >= 7.0 {
            self.target = -dy.signum() * 0.78;
            self.anchor = tip;
        }
        self.tilt += (self.target - self.tilt) * (1.0 - (-18.0 * dt).exp());
        (self.target - self.tilt).abs() > 0.005
    }

    fn paint(&self, painter: &egui::Painter, tip: Pos2, canvas: Rect) {
        let scale = (canvas.height() / 640.0).clamp(0.65, 1.5);
        let axis = egui::Vec2::angled(self.tilt) * scale;
        let normal = vec2(-axis.y, axis.x);
        let at = |x: f32, y: f32| tip + axis * x + normal * y;
        let wood = |start, end, a: f32, b: f32, offset: egui::Vec2, color| {
            let points = vec![
                at(start, -a) + offset,
                at(end, -b) + offset,
                at(end, b) + offset,
                at(start, a) + offset,
            ];
            painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
        };
        let rgb = Color32::from_rgb;
        let zero = egui::Vec2::ZERO;
        wood(
            0.,
            175.,
            1.,
            6.,
            vec2(2., 3.) * scale,
            Color32::from_black_alpha(85),
        );
        wood(0., 170., 0.9, 5., zero, rgb(104, 59, 20));
        wood(2., 169., 0.6, 3.9, zero, rgb(223, 161, 67));
        wood(124., 175., 5., 6., zero, rgb(109, 58, 19));
        wood(126., 174., 4., 5., zero, rgb(202, 132, 47));
        painter.line_segment(
            [at(5., -0.3), at(172., -2.6)],
            Stroke::new(1.5 * scale, rgb(255, 227, 151)),
        );
        for x in [125., 130., 170.] {
            painter.line_segment(
                [at(x, -5.), at(x, 5.)],
                Stroke::new(scale, rgb(122, 74, 30)),
            );
        }
    }
}

pub fn button(ui: &mut Ui, enabled: bool, hint: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(28., 28.), Sense::click());
    let color = if enabled {
        Color32::YELLOW
    } else if response.hovered() {
        crate::theme::DARK.accent
    } else {
        crate::theme::DARK.text
    };
    let c = rect.center();
    let pencil =
        [(-8., 8.), (-7., 3.), (4., -8.), (8., -4.), (-3., 7.)].map(|(x, y)| c + vec2(x, y));
    ui.painter().add(egui::Shape::convex_polygon(
        pencil.to_vec(),
        color,
        Stroke::NONE,
    ));
    ui.painter().line_segment(
        [c + vec2(1., -5.), c + vec2(5., -1.)],
        Stroke::new(1.5, Color32::BLACK),
    );
    response.on_hover_text(hint).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_follows_vertical_approach_and_ignores_jitter() {
        let mut p = Pointer::new(pos2(0., 10.));
        p.follow(pos2(0., 30.), 0.1);
        assert!(p.tilt < 0.);
        p.follow(pos2(30., 28.), 0.1);
        assert!(p.tilt < 0.);
        p.follow(pos2(30., 10.), 0.1);
        assert!(p.tilt > 0.);
    }

    #[test]
    fn ink_lasts_only_for_the_current_pause() {
        for (paused, pos) in [(false, 100), (true, 200)] {
            let mut ink = Drawing {
                enabled: true,
                ..Default::default()
            };
            ink.sync(false, 80);
            assert!(ink.enabled && ink.frame.is_none());
            ink.lines.push(vec![pos2(0.5, 0.5)]);
            ink.sync(true, 100);
            assert!(ink.enabled && !ink.lines.is_empty());
            ink.sync(paused, pos);
            ink.sync(true, 100);
            assert!(ink.enabled && ink.lines.is_empty() && ink.frame.is_none());
        }
    }
}
