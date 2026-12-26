use super::*;
use gpui::{App, Context, Entity, Rgba, Window, div, hsla, prelude::*, px, rgb, size};
use image::RgbaImage;
use std::{cell::Cell, rc::Rc, time::Duration};
use tempfile::TempDir;

const WIDTH: f32 = 300.;
const HEIGHT: f32 = 200.;
const DARK: u32 = 0x101820;
const LIGHT: u32 = 0xf0f4f8;
const LOAD: Duration = Duration::from_secs(2);

/// Content loads on a timer. Rows above the window height scroll.
struct Page {
    background: Rgba,
    rows: usize,
    loaded: bool,
    page: ScrollHandle,
    inner: ScrollHandle,
}

const ROW: f32 = 40.;
const INNER_HEIGHT: f32 = 60.;
const INNER_CONTENT: f32 = 600.;

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let inner = div()
            .id("inner")
            .flex_none()
            .h(px(INNER_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&self.inner)
            .child(div().h(px(INNER_CONTENT)));
        let rows = (0..self.rows).map(|i| {
            div()
                .flex_none()
                .h(px(ROW))
                .text_color(hsla(0.6, 0.8, 0.5, 1.))
                .child(format!("Seeded row {i}"))
        });
        div()
            .id("page")
            .size_full()
            .flex()
            .flex_col()
            .bg(self.background)
            .overflow_y_scroll()
            .track_scroll(&self.page)
            .when(self.loaded, |page| page.child(inner).children(rows))
    }
}

/// Counts running apps so a leak after a failure shows.
struct Running(Rc<Cell<isize>>, Entity<Page>);
impl Drop for Running {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

#[derive(Default)]
struct Fixture {
    switches: bool,
    include_inner: bool,
    fail_open: Option<usize>,
    opened: usize,
    launches: Vec<u32>,
    layouts: usize,
    running: Rc<Cell<isize>>,
}

impl Demo for Fixture {
    type Shot = usize;
    type Scheme = u32;
    type App = Running;

    fn launch(&mut self, stage: &mut Stage, scheme: &u32) -> Result<Running> {
        self.launches.push(*scheme);
        let background = rgb(*scheme);
        let window = stage.open(|_: &mut Window, cx: &mut App| {
            cx.new(|_| Page {
                background,
                rows: 0,
                loaded: false,
                page: ScrollHandle::new(),
                inner: ScrollHandle::new(),
            })
        })?;
        let page = stage.app(|cx| window.entity(cx))?;
        self.running.set(self.running.get() + 1);
        Ok(Running(self.running.clone(), page))
    }
    fn switches_schemes(&self) -> bool {
        self.switches
    }
    fn set_scheme(&mut self, stage: &mut Stage, app: &mut Running, scheme: &u32) -> Result<()> {
        stage.app(|cx| {
            app.1.update(cx, |page, cx| {
                page.background = rgb(*scheme);
                cx.notify();
            })
        });
        Ok(())
    }
    fn open(&mut self, stage: &mut Stage, app: &mut Running, shot: &usize) -> Result<()> {
        self.opened += 1;
        if self.fail_open == Some(self.opened) {
            return Err("navigation".into());
        }
        let page = app.1.clone();
        stage.app(|cx| {
            page.update(cx, |page, cx| {
                page.rows = *shot;
                page.loaded = false;
                let load = cx.background_executor().timer(LOAD);
                cx.spawn(async move |page, cx| {
                    load.await;
                    page.update(cx, |page, cx| {
                        page.loaded = true;
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            })
        });
        stage.until("content", |stage| {
            Ok(stage.app(|cx| page.read(cx).loaded).then_some(()))
        })
    }
    fn after_layout(&mut self, _: &mut Stage, _: &mut Running) -> Result<()> {
        self.layouts += 1;
        Ok(())
    }
    fn overflow(&mut self, stage: &mut Stage, app: &mut Running) -> Result<Pixels> {
        let (page, inner) = stage.app(|cx| {
            let page = app.1.read(cx);
            (page.page.clone(), page.inner.clone())
        });
        let inner = self.include_inner.then_some(&inner);
        Ok(largest_overflow([&page].into_iter().chain(inner)))
    }
}

const SHOTS: [(&str, usize); 2] = [("tall", 10), ("short", 1)];
const SCHEMES: [(&str, u32); 2] = [("dark", DARK), ("light", LIGHT)];

fn run(demo: &mut Fixture, dir: &Path) -> Result<Vec<PathBuf>> {
    let options = CaptureOptions {
        viewport: size(px(WIDTH), px(HEIGHT)),
        out_dir: dir,
        shots: &SHOTS,
        schemes: &SCHEMES,
    };
    capture_screenshots(&options, demo)
}

fn read(path: &Path) -> RgbaImage {
    image::open(path).unwrap().into_rgba8()
}

fn corner(image: &RgbaImage) -> u32 {
    let [r, g, b, a] = image.get_pixel(image.width() - 1, image.height() - 1).0;
    assert_eq!(a, u8::MAX);
    u32::from_be_bytes([0, r, g, b])
}

#[test]
fn shots_grow_to_their_content_and_the_viewport_is_restored() {
    let dir = TempDir::new().unwrap();
    let mut demo = Fixture {
        switches: true,
        ..Default::default()
    };
    let files = run(&mut demo, &dir.path().join("made").join("here")).unwrap();
    let names: Vec<_> = files.iter().map(|f| f.file_name().unwrap()).collect();
    assert_eq!(
        names,
        [
            "tall-dark.png",
            "short-dark.png",
            "tall-light.png",
            "short-light.png"
        ]
    );
    assert!(files.iter().all(|file| file.is_absolute()));
    let grown = (INNER_HEIGHT + SHOTS[0].1 as f32 * ROW) as u32;
    for (file, (height, color)) in files.iter().zip([
        (grown, DARK),
        (HEIGHT as u32, DARK),
        (grown, LIGHT),
        (HEIGHT as u32, LIGHT),
    ]) {
        let image = read(file);
        assert_eq!(image.dimensions(), (WIDTH as u32, height));
        assert_eq!(corner(&image), color);
        let background = *image.get_pixel(image.width() - 1, 0);
        assert!(image.pixels().any(|p| *p != background), "no text drawn");
    }
    assert_eq!(demo.launches, [DARK]);
    // Two layouts for each grown shot, one for the others.
    assert_eq!(demo.layouts, 6);
    assert_eq!(demo.running.get(), 0);
}

#[test]
fn separate_launches_match_and_repeat_runs_are_identical() {
    let dir = TempDir::new().unwrap();
    let captures = [true, false, false].map(|switches| {
        let mut demo = Fixture {
            switches,
            ..Default::default()
        };
        let files = run(&mut demo, dir.path()).unwrap();
        let launches = if switches {
            &[DARK][..]
        } else {
            &[DARK, LIGHT]
        };
        assert_eq!(demo.launches, launches);
        let bytes = |file| fs::read(file).unwrap();
        files.into_iter().map(bytes).collect::<Vec<_>>()
    });
    assert!(captures[0] == captures[1] && captures[1] == captures[2]);
}

#[test]
fn a_failed_scene_stops_the_run_and_closes_the_app() {
    let dir = TempDir::new().unwrap();
    let mut demo = Fixture {
        fail_open: Some(3),
        ..Default::default()
    };
    let error = run(&mut demo, dir.path()).unwrap_err();
    assert_eq!(error.to_string(), "navigation");
    assert_eq!(demo.launches, [DARK, LIGHT]);
    assert_eq!(demo.running.get(), 0);
}

#[test]
fn nested_panels_count_only_when_the_demo_includes_them() {
    let dir = TempDir::new().unwrap();
    let hidden = INNER_CONTENT - INNER_HEIGHT;
    for (include_inner, height) in [(false, HEIGHT), (true, HEIGHT + hidden)] {
        let mut demo = Fixture {
            include_inner,
            ..Default::default()
        };
        let files = run(&mut demo, dir.path()).unwrap();
        assert_eq!(read(&files[1]).height(), height as u32);
    }
}

#[test]
fn waits_accept_false_time_out_and_stop_on_a_reason() {
    let mut stage = Stage::new(size(px(WIDTH), px(HEIGHT)));
    assert!(!stage.until("content", |_| Ok(Some(false))).unwrap());
    let probes = Cell::new(0);
    let count = || probes.set(probes.get() + 1);
    let error = stage
        .until::<()>("content", |_| {
            count();
            Err("the app exited".into())
        })
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "the app exited while waiting for content"
    );
    assert_eq!(probes.get(), 1);
    let error = stage.until::<()>("content", |_| Ok(None)).unwrap_err();
    assert_eq!(error.to_string(), "timed out waiting for content");
    let error = stage.settle().unwrap_err().to_string();
    assert_eq!(error, "the demo opened no window");
}
