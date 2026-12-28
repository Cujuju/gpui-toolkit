use crate::heading;
use cujuju_three::{
    Frame, ThreeView,
    three_rs::{
        Color, DirectionalLight, HemisphereLight, Mesh, MeshBasicNodeMaterial, PerspectiveCamera,
        Scene, Vector3, geometries::box_geometry,
    },
};
use cujuju_ui::{
    context_menu::{ContextMenu, ContextMenuOptions, MenuItem},
    theme::theme,
};
use gpui::{
    AnyView, App, Bounds, Context, Entity, MouseButton, Pixels, TextAlign, TextRun, Window, canvas,
    div, point, prelude::*, px,
};
use std::rc::Rc;

const BARS: [(&str, f64, f64, u32); 3] = [
    ("April", -1.5, 1.5, 0x60a5fa),
    ("May", 0., 2.6, 0x34d399),
    ("June", 1.5, 2., 0xfbbf24),
];
const FOV: f64 = 42.;
const NEAR: f64 = 0.1;
const FAR: f64 = 100.;
const CAMERA_DISTANCE: f64 = 8.;
const CAMERA_HEIGHT: f64 = 5.;
const TARGET: Vector3 = Vector3::new(0., 1.3, 0.);
const ANGLE: f64 = std::f64::consts::FRAC_PI_6;
const LABEL_HEIGHT: f32 = 20.;

pub fn demo(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let scene = Scene::new();
        let white = Color::from_hex(0xffffff);
        scene.add(&HemisphereLight::new(white, Color::from_hex(0x8899aa), 1.));
        let sun = DirectionalLight::new(white, 1.);
        sun.borrow_mut().position.set(2., 4., 3.);
        scene.add(&sun);
        for (_, x, height, color) in BARS {
            let geometry = box_geometry(1., height, 1., 1, 1, 1);
            let bar = Mesh::new(
                Rc::new(geometry),
                MeshBasicNodeMaterial::phong(Color::from_hex(color)),
            );
            bar.borrow_mut().position.set(x, height / 2., 0.);
            scene.add(&bar);
        }
        Chart {
            scene,
            camera: PerspectiveCamera::new(FOV, 1., NEAR, FAR),
            view: ThreeView::default(),
            angle: ANGLE,
            dirty: true,
            labels: true,
            menu: cx.new(|cx| ContextMenu::new(window, cx)),
        }
    })
    .into()
}

struct Chart {
    scene: Scene,
    camera: PerspectiveCamera,
    view: ThreeView,
    angle: f64,
    dirty: bool,
    labels: bool,
    menu: Entity<ContextMenu>,
}

impl Chart {
    fn prepare(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Result<Option<Frame>> {
        let aspect = f64::from(f32::from(bounds.size.width))
            / f64::from(f32::from(bounds.size.height)).max(1.);
        if aspect <= 0. {
            return Ok(None);
        }
        if self.dirty || self.camera.aspect != aspect {
            self.dirty = true;
            self.camera.aspect = aspect;
            self.camera.update_projection_matrix();
            self.camera.node.borrow_mut().position.set(
                self.angle.sin() * CAMERA_DISTANCE,
                CAMERA_HEIGHT,
                self.angle.cos() * CAMERA_DISTANCE,
            );
            self.camera.look_at(&TARGET);
            self.camera.update_matrix_world();
        }
        let frame = self.view.prepare(
            bounds,
            self.dirty,
            &mut self.scene,
            &mut self.camera,
            window,
            cx,
        )?;
        if frame.is_some() {
            self.dirty = false;
        }
        Ok(frame)
    }

    fn menu(&self, event: &gpui::MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let chart = cx.weak_entity();
        let item = MenuItem::new(
            if self.labels {
                "Hide labels"
            } else {
                "Show labels"
            },
            move |_, cx| {
                let _ = chart.update(cx, |this, cx| {
                    this.labels = !this.labels;
                    cx.notify();
                });
            },
        );
        let options = ContextMenuOptions::new([item.into()])
            .focus_first()
            .occlude_backdrop();
        self.menu.update(cx, |menu, cx| {
            menu.open(event.position, options, window, cx)
        });
    }
}

fn label(text: &str, bounds: Bounds<Pixels>, x: f32, y: f32, window: &mut Window, cx: &mut App) {
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
        color: theme(window, cx).text.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.to_owned().into(), px(14.), &[run], None);
    let at = bounds.origin
        + point(
            bounds.size.width * x - line.width / 2.,
            bounds.size.height * y - px(LABEL_HEIGHT),
        );
    let _ = line.paint(at, px(LABEL_HEIGHT), TextAlign::Left, None, window, cx);
}

impl Render for Chart {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prepare = cx.entity();
        let paint = cx.entity();
        let chart = canvas(
            move |bounds, window, cx| {
                prepare.update(cx, |chart, cx| chart.prepare(bounds, window, cx))
            },
            move |bounds, result, window, cx| match result {
                Ok(Some(frame)) => {
                    frame.paint(window);
                    let chart = paint.read(cx);
                    if chart.labels {
                        let positions = BARS.map(|(name, x, height, _)| {
                            let mut p = Vector3::new(x, height, 0.);
                            p.project(&chart.camera);
                            (name, (1. + p.x) as f32 / 2., (1. - p.y) as f32 / 2.)
                        });
                        for (name, x, y) in positions {
                            label(name, bounds, x, y, window, cx);
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => label(&error.to_string(), bounds, 0.5, 0.5, window, cx),
            },
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .child(heading("3D scene"))
            .child("Click to switch camera angles. Right-click to show or hide GPUI labels.")
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.angle = -this.angle;
                            this.dirty = true;
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event, window, cx| this.menu(event, window, cx)),
                    )
                    .child(chart.size_full()),
            )
            .child(self.menu.clone())
    }
}
