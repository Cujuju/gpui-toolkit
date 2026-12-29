use super::{Rgb, Selection, normalized};
use ashpd::desktop::{Color, ResponseError};
use std::{sync::Weak, time::Duration};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    image::Image,
    protocol::{
        Event,
        xproto::{ConnectionExt, EventMask, GrabMode, GrabStatus},
    },
};

const PORTAL_ERROR: &str = "Screen picking needs a desktop portal with PickColor support.";
const X11_ERROR: &str = "Could not start screen picking on this X display.";
// X11 cursorfont.h and keysymdef.h.
const CROSSHAIR: u16 = 34;
const ESCAPE: u32 = 0xff1b;
// Bound cancellation latency while the X server has the pointer grabbed.
const POLL: Duration = Duration::from_millis(16);

pub(super) async fn pick(session: Weak<()>, executor: gpui::BackgroundExecutor) -> Selection {
    if session.strong_count() == 0 {
        return Ok(None);
    }
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var_os("WAYLAND_SOCKET").is_some_and(|v| !v.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"));
    // XWayland cannot see native Wayland windows.
    if !wayland && std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
        return executor
            .spawn_blocking(move || x11(session).map_err(|_| X11_ERROR))
            .await;
    }
    match Color::pick()
        .send()
        .await
        .and_then(|request| request.response())
    {
        Ok(c) => Ok(Some(normalized([c.red(), c.green(), c.blue()]))),
        // xdg-desktop-portal-wlr reports Escape as Other when slurp exits.
        Err(
            ashpd::Error::Response(ResponseError::Cancelled | ResponseError::Other)
            | ashpd::Error::Portal(ashpd::PortalError::Cancelled(_)),
        ) => Ok(None),
        Err(_) => Err(PORTAL_ERROR),
    }
}

fn x11(session: Weak<()>) -> Result<Option<Rgb>, Box<dyn std::error::Error>> {
    // Closing this dedicated connection releases all grabs, cursor and font on every exit.
    if session.strong_count() == 0 {
        return Ok(None);
    }
    let (conn, index) = x11rb::connect(None)?;
    let setup = conn.setup();
    let screen = &setup.roots[index];
    let root = screen.root;
    let font = conn.generate_id()?;
    let cursor = conn.generate_id()?;
    conn.open_font(font, b"cursor")?.check()?;
    let white = u16::MAX;
    conn.create_glyph_cursor(
        cursor,
        font,
        font,
        CROSSHAIR,
        CROSSHAIR + 1,
        0,
        0,
        0,
        white,
        white,
        white,
    )?
    .check()?;
    let first = setup.min_keycode;
    let keys = conn
        .get_keyboard_mapping(first, setup.max_keycode - first + 1)?
        .reply()?;
    let escape = keys
        .keysyms
        .chunks(usize::from(keys.keysyms_per_keycode).max(1))
        .position(|row| row.first() == Some(&ESCAPE))
        .ok_or("Escape key not mapped")? as u8
        + first;
    let mode = GrabMode::ASYNC;
    if conn
        .grab_keyboard(false, root, CURRENT_TIME, mode, mode)?
        .reply()?
        .status
        != GrabStatus::SUCCESS
    {
        return Err("Keyboard already grabbed".into());
    }
    let grab = conn
        .grab_pointer(
            false,
            root,
            EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE,
            mode,
            mode,
            NONE,
            cursor,
            CURRENT_TIME,
        )?
        .reply()?;
    if grab.status != GrabStatus::SUCCESS {
        return Err("Pointer already grabbed".into());
    }
    while session.strong_count() != 0 {
        match conn.poll_for_event()? {
            Some(Event::KeyPress(key)) if key.detail == escape => break,
            Some(Event::ButtonRelease(e)) => {
                if matches!(e.detail, 2 | 3) {
                    break;
                }
                if e.detail != 1 {
                    continue;
                }
                let (image, _) = Image::get(&conn, root, e.root_x, e.root_y, 1, 1)?;
                let colors = conn
                    .query_colors(screen.default_colormap, &[image.get_pixel(0, 0)])?
                    .reply()?;
                let color = colors.colors.first().ok_or("No pixel")?;
                return Ok(Some(normalized(
                    [color.red, color.green, color.blue]
                        .map(|n| f64::from(n) / f64::from(u16::MAX)),
                )));
            }
            None => std::thread::sleep(POLL),
            _ => {}
        }
    }
    Ok(None)
}
