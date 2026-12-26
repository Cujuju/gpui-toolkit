//! The real updater against releases built in a temporary folder. Installing is a dry run.
mod feed;

use crate::{button, log::EventLog, page_scroll};
use cujuju_ui::theme::theme;
use cujuju_updates::{
    Host, Launcher, Request, UpdateChannel, UpdateStatus, Updater, UpdaterEvent, UpdaterOptions,
};
use feed::Fixture;
use gpui::{
    AnyView, App, Context, Div, Entity, FocusHandle, FontWeight, Role, ScrollHandle, Task, Window,
    div, prelude::*, px, relative,
};
use std::{
    ffi::OsString,
    fs::File,
    io,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
    time::Duration,
};

/// How often a running check or download refreshes the page.
const REFRESH: Duration = Duration::from_millis(50);
const PROGRESS_HEIGHT: f32 = 6.;
const BYTES_PER_KB: u64 = 1024;
const PERCENT: f32 = 100.;

pub fn demo(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Updates::new(window, cx)).into()
}

/// Records installer commands and starts nothing.
#[derive(Default)]
struct DryRun(Mutex<Vec<String>>);

impl DryRun {
    fn record(&self, program: &Path, args: &[OsString]) -> io::Result<()> {
        let name = program.file_name().unwrap_or_default();
        let mut words = vec![name.to_string_lossy().into_owned()];
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            let text = arg.to_string_lossy();
            if text == "-EncodedCommand" {
                words.push(text.into_owned());
                if iter.next().is_some() {
                    words.push("<windows-update-guard>".into());
                }
            } else {
                words.push(text.into_owned());
            }
        }
        self.0.lock().unwrap().push(words.join(" "));
        Ok(())
    }
}
impl Launcher for DryRun {
    fn start(&self, program: &Path, args: &[OsString], _: Option<File>) -> io::Result<()> {
        self.record(program, args)
    }
    fn start_elevated(&self, program: &Path, args: &[OsString]) -> io::Result<()> {
        self.record(program, args)
    }
}

struct Session {
    fixture: Arc<Fixture>,
    launches: Arc<DryRun>,
    automatic: Arc<AtomicBool>,
    updater: Updater,
    events: Receiver<UpdaterEvent>,
}

impl Session {
    fn new() -> Result<Self, String> {
        let fixture = Arc::new(Fixture::new().map_err(|error| error.to_string())?);
        let launches = Arc::new(DryRun::default());
        let automatic = Arc::new(AtomicBool::new(false));
        let (network, channel, auto) = (fixture.clone(), fixture.clone(), automatic.clone());
        let updater = Updater::new(UpdaterOptions {
            app_name: feed::APP.into(),
            version: feed::INSTALLED.into(),
            packaged: true,
            repo: feed::REPO.into(),
            public_key: fixture.public_key.clone(),
            signature_context: feed::CONTEXT.into(),
            dir: fixture.update_dir(),
            channel: Box::new(move || channel.channel()),
            auto_download: Box::new(move || auto.load(Ordering::Relaxed)),
            install_on_quit: Box::new(|| false),
            relaunch_args: Vec::new(),
            // A real app quits here and calls `handle_quit` on its way out.
            quit: Box::new(|| {}),
            transport: Arc::new(move |request: &Request<'_>| network.get(request)),
            launcher: launches.clone(),
            host: Host {
                platform: Some(feed::PLATFORM),
                arch: feed::ARCH.into(),
                exe: fixture.app_exe(),
                appimage: None,
            },
        });
        Ok(Self {
            events: updater.subscribe(),
            fixture,
            launches,
            automatic,
            updater,
        })
    }
}

enum Stage {
    Preparing,
    Failed(String),
    Running(Session),
    Quit { command: String },
}

pub struct Updates {
    focus: FocusHandle,
    scroll: ScrollHandle,
    stage: Stage,
    log: Entity<EventLog>,
    /// The running check or download. Replacing it only stops page refreshes.
    work: Option<Task<()>>,
    /// The channel changed during that work, which may have read the old one.
    recheck: bool,
}

fn name(status: &UpdateStatus) -> &'static str {
    match status {
        UpdateStatus::Unavailable { .. } => "unavailable",
        UpdateStatus::Idle => "idle",
        UpdateStatus::Checking => "checking",
        UpdateStatus::UpToDate { .. } => "up to date",
        UpdateStatus::Available { .. } => "available",
        UpdateStatus::Downloading { .. } => "downloading",
        UpdateStatus::Ready { .. } => "ready",
        UpdateStatus::Error { .. } => "error",
    }
}

/// Text for the user, and progress while downloading.
fn describe(status: &UpdateStatus) -> (String, Option<u8>) {
    let kind = |nightly: &bool| if *nightly { "nightly" } else { "stable" };
    let text = match status {
        UpdateStatus::Unavailable { reason } => reason.clone(),
        UpdateStatus::Idle => "Not checked yet".into(),
        UpdateStatus::Checking => "Checking for updates".into(),
        UpdateStatus::UpToDate { .. } => "Up to date".into(),
        UpdateStatus::Available { version, nightly } => {
            format!("Version {version} ({}) is available", kind(nightly))
        }
        UpdateStatus::Downloading {
            version, percent, ..
        } => return (format!("Downloading {version}"), Some(*percent)),
        UpdateStatus::Ready { version, nightly } => {
            format!("Version {version} ({}) is ready to install", kind(nightly))
        }
        UpdateStatus::Error { message } => format!("Update failed: {message}"),
    };
    (text, None)
}

impl Updates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut page = Self {
            focus,
            scroll: page_scroll(cx),
            stage: Stage::Preparing,
            log: cx.new(|_| EventLog::default()),
            work: None,
            recheck: false,
        };
        // Quitting doesn't drop views, and the session owns a temporary folder.
        cx.on_app_quit(|page, _| {
            page.work = None;
            page.stage = Stage::Preparing;
            async {}
        })
        .detach();
        page.restart(cx);
        page
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        self.stage = Stage::Preparing;
        self.recheck = false;
        let session = cx.background_spawn(async { Session::new() });
        self.work = Some(cx.spawn(async move |page, cx| {
            let session = session.await;
            page.update(cx, |page, cx| {
                page.stage = match session {
                    Ok(session) => Stage::Running(session),
                    Err(error) => Stage::Failed(error),
                };
                page.work = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn session(&self) -> Option<&Session> {
        match &self.stage {
            Stage::Running(session) => Some(session),
            _ => None,
        }
    }

    /// The updater blocks, so it runs in the background while the page follows its events.
    fn run(&mut self, operation: fn(&Updater), cx: &mut Context<Self>) {
        let Some(session) = self.session().filter(|_| self.work.is_none()) else {
            return;
        };
        let updater = session.updater.clone();
        let operation = cx.background_spawn(async move { operation(&updater) });
        self.work = Some(cx.spawn(async move |page, cx| {
            while !operation.is_ready() {
                cx.background_executor().timer(REFRESH).await;
                page.update(cx, |page, cx| page.read_events(cx)).ok();
            }
            page.update(cx, |page, cx| {
                page.read_events(cx);
                page.work = None;
                if std::mem::take(&mut page.recheck) {
                    page.run(Updater::check, cx);
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn read_events(&mut self, cx: &mut Context<Self>) {
        let Stage::Running(session) = &self.stage else {
            return;
        };
        let events: Vec<_> = session.events.try_iter().collect();
        for event in events {
            let (name, detail) = match &event {
                UpdaterEvent::Status(status) => {
                    let (text, percent) = describe(status);
                    let percent = percent.map(|percent| format!(" {percent}%"));
                    (name(status), text + &percent.unwrap_or_default())
                }
                UpdaterEvent::Found { version } => ("found", version.clone()),
            };
            self.log.update(cx, |log, cx| log.record(name, detail, cx));
        }
        cx.notify();
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session().filter(|_| self.work.is_none()) else {
            return;
        };
        session.updater.quit_and_install();
        session.updater.handle_quit();
        let command = session.launches.0.lock().unwrap().pop();
        self.read_events(cx);
        if let Some(command) = command {
            self.log
                .update(cx, |log, cx| log.record("dry run", &command, cx));
            self.stage = Stage::Quit { command };
            cx.notify();
        }
    }

    fn set_channel(&mut self, channel: UpdateChannel, cx: &mut Context<Self>) {
        if let Some(session) = self.session() {
            session.fixture.set_channel(channel);
            self.recheck = self.work.is_some();
            self.run(Updater::check, cx);
            cx.notify();
        }
    }

    fn controls(&self, session: &Session, cx: &mut Context<Self>) -> Div {
        let t = theme(cx);
        let channel = session.fixture.channel();
        let row = || div().flex().flex_wrap().gap_2().items_center();
        let label = move |text| div().w_24().text_color(t.muted).child(text);
        let channels = [
            ("channel-stable", "Stable", UpdateChannel::Stable),
            ("channel-nightly", "Nightly", UpdateChannel::Nightly),
        ]
        .map(|(id, text, value)| {
            button(id, text, t, channel == value)
                .on_click(cx.listener(move |page, _, _, cx| page.set_channel(value, cx)))
        });
        let flags = [
            (
                "automatic",
                "Automatic downloads",
                session.automatic.clone(),
            ),
            ("damage", "Damage downloads", session.fixture.damage.clone()),
        ];
        let flags = flags.map(|(id, text, flag)| {
            button(id, text, t, flag.load(Ordering::Relaxed)).on_click(cx.listener(
                move |_, _, _, cx| {
                    flag.fetch_xor(true, Ordering::Relaxed);
                    cx.notify();
                },
            ))
        });
        let status = session.updater.status();
        let action = match status {
            UpdateStatus::Available { .. } => Some(
                button("download", "Download", t, true)
                    .on_click(cx.listener(|page, _, _, cx| page.run(Updater::download, cx))),
            ),
            UpdateStatus::Ready { .. } => Some(
                button("install", "Install and restart", t, true)
                    .on_click(cx.listener(|page, _, _, cx| page.install(cx))),
            ),
            _ => None,
        };
        let check = button("check", "Check now", t, false)
            .on_click(cx.listener(|page, _, _, cx| page.run(Updater::check, cx)));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(row().child(label("Channel")).children(channels))
            .child(row().child(label("Options")).children(flags))
            .child(row().child(label("Update")).child(check).children(action))
    }
}

impl Render for Updates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let card = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_4()
            .p_4()
            .rounded_md()
            .border_1()
            .border_color(t.border)
            .bg(t.surface);
        let restart = button("restart", "Start over", t, false)
            .on_click(cx.listener(|page, _, _, cx| page.restart(cx)));
        let body = match &self.stage {
            Stage::Preparing => card.child("Building signed demo releases"),
            Stage::Failed(error) => card
                .child(div().text_color(t.red).child(error.clone()))
                .child(div().flex().child(restart)),
            Stage::Quit { command } => card
                .child("The app would quit now and start this installer")
                .child(
                    div()
                        .id("command")
                        .debug_selector(|| "command".into())
                        .text_color(t.accent)
                        .child(command.clone()),
                )
                .child(div().flex().child(restart)),
            Stage::Running(session) => {
                let status = session.updater.status();
                let (text, percent) = describe(&status);
                let color = match status {
                    UpdateStatus::Error { .. } => t.red,
                    UpdateStatus::Ready { .. } => t.green,
                    _ => t.text,
                };
                let downloaded = session.fixture.downloaded.load(Ordering::Relaxed);
                card.child(
                    div()
                        .id("status")
                        .role(Role::Status)
                        .aria_label(text.clone())
                        .text_lg()
                        .text_color(color)
                        .child(text),
                )
                .children(percent.map(|percent| {
                    let done = relative(f32::from(percent) / PERCENT);
                    div()
                        .h(px(PROGRESS_HEIGHT))
                        .rounded_full()
                        .bg(t.surface_2)
                        .child(div().h_full().w(done).rounded_full().bg(t.accent))
                }))
                .child(self.controls(session, cx))
                .child(div().text_xs().text_color(t.muted).child(format!(
                    "Installed {}   ·   {} KB downloaded of a {} KB app",
                    feed::INSTALLED,
                    downloaded.div_ceil(BYTES_PER_KB),
                    feed::APP_BYTES as u64 / BYTES_PER_KB,
                )))
            }
        };
        div()
            .id("updates-page")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .child(
                div()
                    .flex_none()
                    .child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("App updates"),
                    )
                    .child(div().text_color(t.muted).child(
                        "Signed releases come from a temporary folder. Installing only shows the command.",
                    )),
            )
            .child(body)
            .child(self.log.clone())
    }
}

/// Shows a verified nightly update, for captures.
#[cfg(any(test, feature = "capture"))]
impl Updates {
    pub fn seed(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(session) = self.session().filter(|_| self.work.is_none()) else {
            return false;
        };
        match session.updater.status() {
            UpdateStatus::Idle => self.set_channel(UpdateChannel::Nightly, cx),
            UpdateStatus::Available { .. } => self.run(Updater::download, cx),
            UpdateStatus::Ready { .. } => return true,
            status => panic!("the demo update is {status:?}"),
        }
        false
    }
}

#[cfg(test)]
mod tests;
