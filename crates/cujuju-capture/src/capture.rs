use crate::{Result, Stage};
use gpui::{Pixels, ScrollHandle, Size};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// An app that can show seeded scenes. Seed fixed data, times and identifiers, never live ones.
pub trait Demo {
    /// Where to go and what to show, such as a page name.
    type Shot;
    /// What changes a color scheme, such as a palette.
    type Scheme;
    /// The running app. Dropping it, also after a failure, must release its profile and backend.
    type App;

    /// Opens the app's window on the stage.
    fn launch(&mut self, stage: &mut Stage, scheme: &Self::Scheme) -> Result<Self::App>;
    /// Waits for startup.
    fn ready(&mut self, _: &mut Stage, _: &mut Self::App) -> Result<()> {
        Ok(())
    }
    /// True reuses one app for every scheme through `set_scheme`. False launches once per scheme.
    fn switches_schemes(&self) -> bool {
        false
    }
    /// Called for every scheme, the first included, when `switches_schemes` is true.
    fn set_scheme(&mut self, _: &mut Stage, _: &mut Self::App, _: &Self::Scheme) -> Result<()> {
        Ok(())
    }
    /// Shows a scene and waits for its content.
    fn open(&mut self, stage: &mut Stage, app: &mut Self::App, shot: &Self::Shot) -> Result<()>;
    /// Runs after each layout, before measuring and before the image.
    fn after_layout(&mut self, _: &mut Stage, _: &mut Self::App) -> Result<()> {
        Ok(())
    }
    /// How much taller the window must be to show the whole scene. See `largest_overflow`.
    /// Leave out nested panels that should keep scrolling.
    fn overflow(&mut self, _: &mut Stage, _: &mut Self::App) -> Result<Pixels> {
        Ok(Pixels::ZERO)
    }
}

pub struct CaptureOptions<'a, D: Demo> {
    pub viewport: Size<Pixels>,
    pub out_dir: &'a Path,
    /// Names become `<shot>-<scheme>.png`.
    pub shots: &'a [(&'a str, D::Shot)],
    pub schemes: &'a [(&'a str, D::Scheme)],
}

/// The most vertical content hidden in any of these areas.
pub fn largest_overflow<'a>(areas: impl IntoIterator<Item = &'a ScrollHandle>) -> Pixels {
    areas
        .into_iter()
        .map(|area| area.max_offset().y)
        .fold(Pixels::ZERO, Pixels::max)
}

/// Writes every shot in every scheme. Returns absolute paths in scheme, then shot order.
pub fn capture_screenshots<D: Demo>(
    options: &CaptureOptions<'_, D>,
    demo: &mut D,
) -> Result<Vec<PathBuf>> {
    fs::create_dir_all(options.out_dir)?;
    let mut files = Vec::new();
    let schemes = options.schemes;
    let group = if demo.switches_schemes() {
        schemes.len().max(1)
    } else {
        1
    };
    for group in schemes.chunks(group) {
        capture_group(options, demo, group, &mut files)?;
    }
    Ok(files)
}

fn capture_group<D: Demo>(
    options: &CaptureOptions<'_, D>,
    demo: &mut D,
    schemes: &[(&str, D::Scheme)],
    files: &mut Vec<PathBuf>,
) -> Result<()> {
    // The app drops before the stage, which reports views that outlive it.
    let mut stage = Stage::new(options.viewport);
    let mut app = demo.launch(&mut stage, &schemes[0].1)?;
    demo.ready(&mut stage, &mut app)?;
    for (scheme_name, scheme) in schemes {
        if demo.switches_schemes() {
            demo.set_scheme(&mut stage, &mut app, scheme)?;
        }
        for (name, shot) in options.shots {
            demo.open(&mut stage, &mut app, shot)?;
            settle(demo, &mut stage, &mut app)?;
            let below = demo.overflow(&mut stage, &mut app)?.ceil();
            let height = options.viewport.height + below;
            if below > Pixels::ZERO {
                stage.resize(height)?;
                settle(demo, &mut stage, &mut app)?;
            }
            let image = stage.screenshot(height)?;
            if below > Pixels::ZERO {
                stage.resize(options.viewport.height)?;
            }
            let file = options.out_dir.join(format!("{name}-{scheme_name}.png"));
            let file = std::path::absolute(file)?;
            image.save(&file)?;
            files.push(file);
        }
    }
    Ok(())
}

fn settle<D: Demo>(demo: &mut D, stage: &mut Stage, app: &mut D::App) -> Result<()> {
    stage.settle()?;
    demo.after_layout(stage, app)
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
