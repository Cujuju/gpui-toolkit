//! Screenshots of every page with seeded data and a fixed clock.
use crate::{
    DEMO_HEIGHT, DEMO_WIDTH, IGNORE_SETTINGS, PAGES, Page, PageScroll, Playground, bind_keys,
    log::FixedClock, updates::Updates,
};
use cujuju_capture::{CaptureOptions, Demo, Result, Stage, capture_screenshots, largest_overflow};
use gpui::{Pixels, Window, WindowHandle, px, size};
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, SystemTime},
};

/// 2026-01-02 03:04:05 UTC.
const SEEDED_TIME: Duration = Duration::from_secs(1_767_323_045);
/// Outlasts every simulated load in the demos.
const LOADS: Duration = Duration::from_secs(1);

struct Pages;

impl Demo for Pages {
    type Shot = &'static Page;
    /// One of the shell's modes.
    type Scheme = &'static str;
    type App = WindowHandle<Playground>;

    fn launch(&mut self, stage: &mut Stage, scheme: &&'static str) -> Result<Self::App> {
        stage.app(|cx| {
            cx.set_global(FixedClock(SystemTime::UNIX_EPOCH + SEEDED_TIME));
            bind_keys(cx);
        });
        let shell =
            stage.open(|window, cx| gpui::AppContext::new(cx, |cx| Playground::new(window, cx)))?;
        with(stage, shell, |shell, window, cx| {
            shell.mode = scheme;
            shell.apply(window, cx);
        })?;
        Ok(shell)
    }

    fn open(&mut self, stage: &mut Stage, app: &mut Self::App, page: &&'static Page) -> Result<()> {
        with(stage, *app, |shell, window, cx| {
            shell.open(page, window, cx)
        })?;
        stage.advance(LOADS);
        let view = with(stage, *app, |shell, _, _| shell.view.clone())?;
        if let Ok(updates) = view.downcast::<Updates>() {
            stage.until("the demo update", |stage| {
                let ready = stage.app(|cx| updates.update(cx, |page, cx| page.seed(cx)));
                Ok(ready.then_some(()))
            })?;
        }
        Ok(())
    }

    fn overflow(&mut self, stage: &mut Stage, _: &mut Self::App) -> Result<Pixels> {
        Ok(stage.app(|cx| largest_overflow([&cx.default_global::<PageScroll>().0])))
    }
}

fn with<R>(
    stage: &mut Stage,
    shell: WindowHandle<Playground>,
    f: impl FnOnce(&mut Playground, &mut Window, &mut gpui::Context<Playground>) -> R,
) -> Result<R> {
    Ok(stage.app(|cx| shell.update(cx, f))?)
}

pub fn run(out_dir: &Path) -> Result<Vec<PathBuf>> {
    IGNORE_SETTINGS.store(true, Ordering::Relaxed);
    let shots: Vec<_> = PAGES.iter().map(|page| (page.id, page)).collect();
    let options = CaptureOptions {
        viewport: size(px(DEMO_WIDTH), px(DEMO_HEIGHT)),
        out_dir,
        shots: &shots,
        schemes: &[("dark", "Dark"), ("light", "Light")],
    };
    capture_screenshots(&options, &mut Pages)
}

/// Runs `capture <folder>`. None when the arguments ask for the app itself.
#[cfg(feature = "capture")]
pub fn from_args() -> Option<Result<()>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first()? != "capture" {
        return None;
    }
    let [_, folder] = &args[..] else {
        return Some(Err("usage: playground capture <folder>".into()));
    };
    Some(run(Path::new(folder)).map(|files| {
        for file in files {
            println!("{}", file.display());
        }
    }))
}

#[test]
fn every_page_captures_the_same_bytes_twice() {
    let dir = tempfile::tempdir().unwrap();
    let runs = ["first", "second"].map(|name| run(&dir.path().join(name)).unwrap());
    assert_eq!(runs[0].len(), PAGES.len() * 2);
    for (first, second) in runs[0].iter().zip(&runs[1]) {
        assert_eq!(first.file_name(), second.file_name());
        let same = std::fs::read(first).unwrap() == std::fs::read(second).unwrap();
        assert!(same, "{} changed", first.display());
    }
}
