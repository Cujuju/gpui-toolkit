use super::*;
use gpui::{Modifiers, TestAppContext, VisualTestContext};

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    settle(cx);
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    settle(cx);
}

/// Lets the running operation finish and the page notice.
fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked_with_frame();
    cx.advance_clock(REFRESH);
    cx.run_until_parked_with_frame();
}

fn status(page: &Entity<Updates>, cx: &mut VisualTestContext) -> UpdateStatus {
    page.read_with(cx, |page, _| page.session().unwrap().updater.status())
}

fn ready(version: &str, nightly: bool) -> UpdateStatus {
    UpdateStatus::Ready {
        version: version.into(),
        nightly,
    }
}

/// Quits like the app does, which must remove the demo's files.
fn quit(page: &Entity<Updates>, cx: &mut VisualTestContext) {
    let folder = page.read_with(cx, |page, _| page.session().unwrap().fixture.update_dir());
    let folder = folder.parent().unwrap();
    assert!(folder.exists());
    TestAppContext::update(cx, App::shutdown);
    assert!(!folder.exists(), "demo files remain");
}

#[gpui::test]
fn a_damaged_download_recovers_and_installs_as_a_dry_run(cx: &mut TestAppContext) {
    let (page, ref mut cx) = cx.add_window_view(Updates::new);
    click("check", cx);
    let available = UpdateStatus::Available {
        version: feed::STABLE.into(),
        nightly: false,
    };
    assert_eq!(status(&page, cx), available);
    click("damage", cx);
    click("download", cx);
    assert!(matches!(status(&page, cx), UpdateStatus::Error { .. }));
    assert!(cx.debug_bounds("install").is_none());
    click("damage", cx);
    click("check", cx);
    page.read_with(cx, |page, _| {
        let downloaded = &page.session().unwrap().fixture.downloaded;
        downloaded.store(0, Ordering::Relaxed);
    });
    click("download", cx);
    assert_eq!(status(&page, cx), ready(feed::STABLE, false));
    let folder = page.read_with(cx, |page, _| {
        let fixture = &page.session().unwrap().fixture;
        let downloaded = fixture.downloaded.load(Ordering::Relaxed) as usize;
        assert!(
            (1..feed::APP_BYTES / 2).contains(&downloaded),
            "{downloaded}"
        );
        fixture.update_dir()
    });
    click("install", cx);
    page.read_with(cx, |page, _| {
        let Stage::Quit { command } = &page.stage else {
            panic!("no installer command");
        };
        assert!(
            command.contains("-EncodedCommand <windows-update-guard>"),
            "{command}"
        );
    });
    assert!(!folder.parent().unwrap().exists(), "demo files remain");
    click("restart", cx);
    assert_eq!(status(&page, cx), UpdateStatus::Idle);
    quit(&page, cx);
}

#[gpui::test]
fn channels_choose_the_release_and_downloads_can_be_automatic(cx: &mut TestAppContext) {
    let (page, ref mut cx) = cx.add_window_view(Updates::new);
    click("automatic", cx);
    click("channel-nightly", cx);
    assert_eq!(status(&page, cx), ready(feed::NIGHTLY, true));
    // A staged nightly doesn't belong on the stable channel.
    click("channel-stable", cx);
    assert_eq!(status(&page, cx), ready(feed::STABLE, false));
    quit(&page, cx);
}

#[gpui::test]
fn a_channel_change_too_late_for_the_running_check_checks_again(cx: &mut TestAppContext) {
    let (page, ref mut cx) = cx.add_window_view(Updates::new);
    let available = |version: &str, nightly| UpdateStatus::Available {
        version: version.into(),
        nightly,
    };
    click("check", cx);
    assert_eq!(status(&page, cx), available(feed::STABLE, false));
    page.update(cx, |page, cx| {
        // Stands for a check past its last look at the channel.
        page.run(|_| {}, cx);
        page.set_channel(UpdateChannel::Nightly, cx);
    });
    settle(cx);
    settle(cx);
    assert_eq!(status(&page, cx), available(feed::NIGHTLY, true));
    quit(&page, cx);
}
