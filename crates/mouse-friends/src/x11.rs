use anyhow::Result;
use mouse_friends_core::{geometry::Rect, motion::Point};
use serde_json::{Value, json};
use std::os::fd::{AsRawFd, RawFd};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        randr::{ConnectionExt as _, NotifyMask},
        xproto::*,
    },
    rust_connection::RustConnection,
};

pub struct X11 {
    connection: RustConnection,
    root: u32,
    active_window_atom: Atom,
    steam_game_atom: Atom,
    track_focus: bool,
    focus_dirty: bool,
    screens: Vec<Rect>,
    rates: Vec<(Rect, f64)>,
    screen_events: bool,
    screen_dirty: bool,
    // Some(None) means the watched window was checked and is not a Steam game.
    game_metadata: Option<Option<(u32, Vec<String>)>>,
    watched_window: Option<Window>,
}
impl X11 {
    pub fn new() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        // These atoms are stable for the lifetime of the connection. Interning
        // them once avoids two synchronous requests on every game poll.
        let active_window_atom = connection
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")?
            .reply()?
            .atom;
        let steam_game_atom = connection.intern_atom(false, b"STEAM_GAME")?.reply()?.atom;
        let track_focus = connection
            .change_window_attributes(
                root,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
            )
            .is_ok_and(|cookie| cookie.check().is_ok());
        // RandR reports topology changes to this connection. Keeping the
        // subscription local makes periodic refreshes an inexpensive event
        // poll while retaining the existing fallback when unavailable.
        let screen_events = match connection.randr_select_input(
            root,
            NotifyMask::SCREEN_CHANGE
                | NotifyMask::CRTC_CHANGE
                | NotifyMask::OUTPUT_CHANGE
                | NotifyMask::OUTPUT_PROPERTY,
        ) {
            Ok(cookie) => cookie.check().is_ok(),
            Err(_) => false,
        };
        let mut result = Self {
            connection,
            root,
            active_window_atom,
            steam_game_atom,
            track_focus,
            focus_dirty: true,
            screens: Vec::new(),
            rates: Vec::new(),
            screen_events,
            screen_dirty: true,
            game_metadata: None,
            watched_window: None,
        };
        result.refresh_screens();
        Ok(result)
    }
    pub fn refresh_screens(&mut self) {
        self.drain_events();
        if !self.screen_dirty && !self.screens.is_empty() {
            return;
        }
        self.screen_dirty = !self.screen_events;
        self.rates.clear();
        if let Ok(cookie) = self.connection.randr_get_monitors(self.root, true) {
            if let Ok(reply) = cookie.reply() {
                self.screens = reply
                    .monitors
                    .into_iter()
                    .map(|m| Rect::new(m.x as f64, m.y as f64, m.width as f64, m.height as f64))
                    .collect();
            }
        }
        if self.screens.is_empty() {
            let screen = &self.connection.setup().roots[0];
            self.screens.push(Rect::new(
                0.,
                0.,
                screen.width_in_pixels as f64,
                screen.height_in_pixels as f64,
            ));
        }
        if let Ok(cookie) = self
            .connection
            .randr_get_screen_resources_current(self.root)
        {
            if let Ok(resources) = cookie.reply() {
                for crtc in resources.crtcs {
                    if let Ok(cookie) = self
                        .connection
                        .randr_get_crtc_info(crtc, resources.config_timestamp)
                    {
                        if let Ok(info) = cookie.reply() {
                            if let Some(mode) = resources.modes.iter().find(|m| m.id == info.mode) {
                                let total = u64::from(mode.htotal) * u64::from(mode.vtotal);
                                if total > 0 {
                                    self.rates.push((
                                        Rect::new(
                                            info.x as f64,
                                            info.y as f64,
                                            info.width as f64,
                                            info.height as f64,
                                        ),
                                        mode.dot_clock as f64 / total as f64,
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    pub fn screen(&self, point: Point) -> Option<Rect> {
        self.screens.iter().copied().find(|r| r.contains(point))
    }
    pub fn interval(&self, point: Point) -> std::time::Duration {
        let rate = self
            .rates
            .iter()
            .find(|(r, _)| r.contains(point))
            .map(|(_, rate)| *rate)
            .unwrap_or(60.)
            .max(60.);
        std::time::Duration::from_millis((1000. / rate).round().max(8.) as u64)
    }
    pub fn game(&mut self, point: Point) -> Option<Value> {
        (self.game_inner(point)).ok().flatten()
    }
    pub fn fd(&self) -> RawFd {
        self.connection.stream().as_raw_fd()
    }
    pub fn drain_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(Some(event)) = self.connection.poll_for_event() {
            match event {
                Event::RandrNotify(_) | Event::RandrScreenChangeNotify(_) => {
                    self.screen_dirty = true
                }
                Event::PropertyNotify(e)
                    if e.window == self.root && e.atom == self.active_window_atom =>
                {
                    self.focus_dirty = true
                }
                Event::PropertyNotify(e)
                    if Some(e.window) == self.watched_window
                        && (e.atom == self.steam_game_atom
                            || e.atom == u32::from(AtomEnum::WM_CLASS)) =>
                {
                    self.game_metadata = None
                }
                Event::DestroyNotify(e) if Some(e.window) == self.watched_window => {
                    self.watched_window = None;
                    self.game_metadata = None;
                    self.focus_dirty = true;
                }
                _ => continue,
            }
            changed = true;
        }
        changed
    }
    fn game_inner(&mut self, point: Point) -> Result<Option<Value>> {
        self.drain_events();
        if self.focus_dirty || !self.track_focus {
            let property = self
                .connection
                .get_property(
                    false,
                    self.root,
                    self.active_window_atom,
                    AtomEnum::WINDOW,
                    0,
                    1,
                )?
                .reply()?;
            let window = property
                .value32()
                .and_then(|mut v| v.next())
                .filter(|w| *w != 0);
            self.watch_window(window)?;
            self.focus_dirty = false;
        }
        let Some(window) = self.watched_window else {
            return Ok(None);
        };
        if self.game_metadata.is_none() {
            let steam = self.connection.get_property(
                false,
                window,
                self.steam_game_atom,
                AtomEnum::ANY,
                0,
                1,
            )?;
            let class = self.connection.get_property(
                false,
                window,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                0,
                1024,
            )?;
            let explicit_id = steam
                .reply()?
                .value32()
                .and_then(|mut v| v.next())
                .unwrap_or(0);
            let classes: Vec<String> = class
                .reply()?
                .value
                .split(|&b| b == 0)
                .filter(|v| !v.is_empty())
                .map(|v| String::from_utf8_lossy(v).into_owned())
                .collect();
            let id = if explicit_id != 0 {
                Some(explicit_id)
            } else {
                classes.iter().find_map(|class| {
                    class
                        .to_lowercase()
                        .strip_prefix("steam_app_")?
                        .parse::<u32>()
                        .ok()
                        .filter(|id| *id != 0)
                })
            };
            self.game_metadata = Some(id.map(|id| (id, classes)));
        }
        let Some((id, classes)) = self.game_metadata.as_ref().and_then(Option::as_ref) else {
            return Ok(None);
        };
        // A window manager can move the parent frame independently. Check live
        // root coordinates and mapping at game cadence only for Steam windows.
        if self
            .connection
            .get_window_attributes(window)?
            .reply()?
            .map_state
            != MapState::VIEWABLE
        {
            return Ok(None);
        }
        let geometry = self.connection.get_geometry(window)?.reply()?;
        let position = self
            .connection
            .translate_coordinates(window, self.root, 0, 0)?
            .reply()?;
        let rect = Rect::new(
            position.dst_x as f64,
            position.dst_y as f64,
            geometry.width as f64,
            geometry.height as f64,
        );
        Ok(rect.contains(point).then(|| json!({"window_id":window,"steam_app_id":id,"classes":classes,"x":rect.x,"y":rect.y,"width":rect.width,"height":rect.height})))
    }
    fn watch_window(&mut self, window: Option<Window>) -> Result<()> {
        if self.watched_window == window {
            return Ok(());
        }
        if let Some(previous) = self.watched_window {
            let _ = self.connection.change_window_attributes(
                previous,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
            );
        }
        if let Some(window) = window {
            self.connection
                .change_window_attributes(
                    window,
                    &ChangeWindowAttributesAux::new()
                        .event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE),
                )?
                .check()?;
        }
        self.game_metadata = None;
        self.watched_window = window;
        Ok(())
    }
}
