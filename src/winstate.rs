//! Main window placement (#97, Settings → Interface → Window): remember the size and
//! position, keep the window above others, resize it to the video.
//!
//! Wayland lets compositors place windows and has no always-on-top for apps, so there
//! only the size is remembered and *Keep window above* has no effect; tiling window
//! managers also ignore size requests for tiled windows.

use crate::config::{self, Config};
use crate::player::Player;
use crate::AppWindow;
use slint::winit_030::{
    winit::dpi::PhysicalPosition, winit::window::WindowLevel, WinitWindowAccessor,
};
use slint::{ComponentHandle, LogicalSize, PhysicalSize};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

/// Whether the window can read its position: 0 = not known yet, 1 = yes, 2 = no.
static POSITION: AtomicU8 = AtomicU8::new(0);
/// A video was fitted this session (*Resize window to fit video: First video only*).
static FITTED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Placement `[x, y, width, height]` (logical px, outer position) read while the
    /// window was still shown, just before it was hidden or closed (#151).
    static LAST_SHOWN: Cell<Option<[i32; 4]>> = const { Cell::new(None) };
}

/// Windows cannot place themselves or stay on top (Wayland). Known for sure once the
/// window is shown ([`shown`]); before that, from the environment.
pub fn wayland() -> bool {
    match POSITION.load(Relaxed) {
        1 => false,
        2 => true,
        _ => cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some(),
    }
}

/// Smallest remembered size that is restored (anything smaller was a glitch).
const MIN: [i32; 2] = [480, 270];

/// Before the window is shown: its remembered size, and its remembered position.
/// The native window does not exist yet, so the position is stored in the window
/// attributes and used when the window is created; otherwise Windows puts it at its
/// own cascade position (#151). It is checked against the connected screens once the
/// window is shown ([`shown`]).
pub fn restore(app: &AppWindow, c: &Config) {
    if !c.stub(config::REMEMBER_WINDOW) {
        return;
    }
    if let Some([x, y, w, h]) = c.interface.window {
        if w >= MIN[0] && h >= MIN[1] {
            app.window().set_size(LogicalSize::new(w as f32, h as f32));
        }
        if !wayland() {
            app.window()
                .set_position(slint::LogicalPosition::new(x as f32, y as f32));
        }
    }
}

/// Keep the outer position `(x, y)` of a window of outer size `(w, h)` on the monitor
/// `(mx, my, mw, mh)`: fully inside when it fits, otherwise with its top-left corner
/// (title bar) on the monitor.
fn clamp(
    (x, y): (i32, i32),
    (w, h): (i32, i32),
    (mx, my, mw, mh): (i32, i32, i32, i32),
) -> (i32, i32) {
    let fit = |v: i32, start: i32, len: i32, size: i32| {
        let max = (start + len - size).max(start);
        v.clamp(start, max)
    };
    (fit(x, mx, mw, w), fit(y, my, mh, h))
}

/// After the window is shown: probe what the platform allows, then restore the
/// remembered position (kept on a connected screen) and apply *Keep window above*.
pub fn shown(app: &AppWindow, c: &Config) {
    let probe = app
        .window()
        .with_winit_window(|w| w.outer_position().is_ok());
    if let Some(ok) = probe {
        POSITION.store(if ok { 1 } else { 2 }, Relaxed);
    }
    if c.stub(config::REMEMBER_WINDOW) && !wayland() {
        if let Some([x, y, ..]) = c.interface.window {
            let sf = app.window().scale_factor();
            // Saved logical px back to the physical outer position that was read.
            let want = (
                (x as f32 * sf).round() as i32,
                (y as f32 * sf).round() as i32,
            );
            app.window().with_winit_window(|w| {
                // The monitor holding the saved top-left corner, else the primary one.
                let mons: Vec<_> = w.available_monitors().collect();
                let holds = |m: &slint::winit_030::winit::monitor::MonitorHandle| {
                    let (p, s) = (m.position(), m.size());
                    want.0 >= p.x
                        && want.1 >= p.y
                        && want.0 < p.x + s.width as i32
                        && want.1 < p.y + s.height as i32
                };
                let Some(m) = mons
                    .iter()
                    .find(|m| holds(m))
                    .cloned()
                    .or_else(|| w.primary_monitor())
                    .or_else(|| mons.first().cloned())
                else {
                    return;
                };
                let (mp, ms) = (m.position(), m.size());
                let (mw, mh) = (ms.width as i32, ms.height as i32);
                let outer = w.outer_size();
                let (px, py) = clamp(
                    want,
                    (outer.width as i32, outer.height as i32),
                    (mp.x, mp.y, mw, mh),
                );
                // Same outer position that `outer_position` reports when saving.
                w.set_outer_position(PhysicalPosition::new(px, py));
            });
        }
    }
    if c.stub(config::ON_TOP) {
        apply_on_top(app, true);
    }
}

/// Keep the window above others or not (no effect on Wayland). The miniplayer is always
/// on top; leaving it restores the setting.
pub fn apply_on_top(app: &AppWindow, on: bool) {
    app.window().with_winit_window(|w| {
        w.set_window_level(if on {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        });
    });
}

/// Placement of the normal window now: outer position (where the platform reports it)
/// and inner size, in logical px. None for the miniplayer, full screen, maximized or
/// minimized window.
fn placement(app: &AppWindow) -> Option<[i32; 4]> {
    let w = app.window();
    if app.get_mini() || w.is_fullscreen() || w.is_maximized() || w.is_minimized() {
        return None;
    }
    let sf = w.scale_factor();
    let size = w.size().to_logical(sf);
    let (mut x, mut y) = (0, 0);
    if !wayland() {
        // winit's outer position, the same one `set_outer_position` takes.
        let p = w
            .with_winit_window(|ww| ww.outer_position().ok())
            .flatten()?;
        x = (p.x as f32 / sf).round() as i32;
        y = (p.y as f32 / sf).round() as i32;
    }
    let g = [x, y, size.width.round() as i32, size.height.round() as i32];
    (g[2] >= MIN[0] && g[3] >= MIN[1]).then_some(g)
}

/// The window is about to be hidden or closed: remember its placement while it is
/// still shown (#151).
pub fn remember(app: &AppWindow) {
    if let Some(g) = placement(app) {
        LAST_SHOWN.with(|l| l.set(Some(g)));
    }
}

/// On exit: remember the size (and position where the platform reports it) of the
/// normal window; full screen, maximized and the miniplayer keep the last one.
/// True when the config changed.
pub fn save(app: &AppWindow, c: &mut Config) -> bool {
    if !c.stub(config::REMEMBER_WINDOW) {
        return false;
    }
    let hidden = app
        .window()
        .with_winit_window(|w| w.is_visible() == Some(false))
        .unwrap_or(false);
    // Closing hides the window first; use the placement read just before that.
    let remembered = LAST_SHOWN.with(|l| l.get());
    let g = if hidden {
        remembered.or_else(|| placement(app))
    } else {
        placement(app).or(remembered)
    };
    let Some(mut g) = g else { return false };
    if wayland() {
        // Wayland cannot read positions: keep the saved ones.
        let [x, y] = c.interface.window.map_or([0, 0], |o| [o[0], o[1]]);
        (g[0], g[1]) = (x, y);
    }
    if c.interface.window == Some(g) {
        return false;
    }
    c.interface.window = Some(g);
    true
}

/// Playback (re)started after a file loaded: size the window to the video
/// (*Resize window to fit video*), at most 90 % of the screen.
pub fn fit_video(app: &AppWindow, p: &Player, c: &Config) {
    let mode = c.fit();
    if mode == config::FIT_CHOICES[0]
        || (mode == config::FIT_CHOICES[2] && FITTED.load(Relaxed))
        || crate::viz::audio_only(p)
    {
        return;
    }
    let w = app.window();
    if app.get_mini() || app.get_fullscreen() || w.is_fullscreen() || w.is_maximized() {
        return;
    }
    let (Ok(vw), Ok(vh)) = (
        p.mpv.get_property::<i64>("dwidth"),
        p.mpv.get_property::<i64>("dheight"),
    ) else {
        return;
    };
    if vw <= 0 || vh <= 0 {
        return;
    }
    FITTED.store(true, Relaxed);
    let screen = w
        .with_winit_window(|ww| ww.current_monitor().map(|m| m.size()))
        .flatten();
    let (vw, vh) = (vw as f64, vh as f64);
    let k = screen.map_or(1.0, |s| {
        (s.width as f64 * 0.9 / vw)
            .min(s.height as f64 * 0.9 / vh)
            .min(1.0)
    });
    w.set_size(PhysicalSize::new(
        (vw * k).round() as u32,
        (vh * k).round() as u32,
    ));
}

#[cfg(test)]
mod tests {
    use super::clamp;

    #[test]
    fn keeps_window_on_monitor() {
        let mon = (0, 0, 1920, 1080);
        assert_eq!(clamp((264, 263), (1282, 752), mon), (264, 263));
        assert_eq!(clamp((-40, -10), (1282, 752), mon), (0, 0));
        assert_eq!(clamp((1500, 900), (1282, 752), mon), (638, 328));
        // Wider than the monitor: keep the left edge (and title bar) visible.
        assert_eq!(clamp((100, 50), (2000, 1200), mon), (0, 0));
        // Second monitor to the left.
        assert_eq!(
            clamp((-2500, 10), (1280, 720), (-1920, 0, 1920, 1080)),
            (-1920, 10)
        );
    }
}
