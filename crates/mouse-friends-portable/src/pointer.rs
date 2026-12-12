//! Sample the current location only. No input hooks, event history or screen capture.
use mouse_friends_core::motion::Point;

#[cfg(target_os = "windows")]
pub fn read(scale: f64) -> Option<Point> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
    let mut point = POINT::default();
    // SAFETY: GetCursorPos writes one POINT to the supplied live stack variable.
    (unsafe { GetCursorPos(&mut point) } != 0)
        .then(|| Point::new(point.x as f64 / scale, point.y as f64 / scale))
}

#[cfg(target_os = "macos")]
pub fn read(_scale: f64) -> Option<Point> {
    use core_graphics::{
        event::CGEvent,
        event_source::{CGEventSource, CGEventSourceStateID},
    };
    // Quartz reports global points, not the physical pixels of a Retina display.
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
    let location = CGEvent::new(source).ok()?.location();
    Some(Point::new(location.x, location.y))
}

#[cfg(target_os = "linux")]
mod x11 {
    use super::Point;
    use x11rb::{
        connection::Connection, protocol::xproto::ConnectionExt, rust_connection::RustConnection,
    };

    struct Display {
        connection: RustConnection,
        root: u32,
    }
    fn connect() -> Option<Display> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        let name = format!("_NET_WM_CM_S{screen}");
        let atom = connection
            .intern_atom(true, name.as_bytes())
            .ok()?
            .reply()
            .ok()?
            .atom;
        if atom == 0
            || connection
                .get_selection_owner(atom)
                .ok()?
                .reply()
                .ok()?
                .owner
                == 0
        {
            return None; // An uncomposited screen would show an opaque box.
        }
        Some(Display { connection, root })
    }
    thread_local! { static DISPLAY: Option<Display> = connect(); }
    pub fn read(scale: f64) -> Option<Point> {
        DISPLAY.with(|display| {
            let d = display.as_ref()?;
            let p = d.connection.query_pointer(d.root).ok()?.reply().ok()?;
            p.same_screen
                .then(|| Point::new(p.root_x as f64 / scale, p.root_y as f64 / scale))
        })
    }
}
#[cfg(target_os = "linux")]
pub use x11::read;
