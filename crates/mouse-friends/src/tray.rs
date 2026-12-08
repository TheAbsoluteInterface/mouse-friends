use crate::desktop::Wake;
use ksni::{
    MenuItem, Tray,
    blocking::{Handle, TrayMethods},
    menu::*,
};
use serde_json::{Value, json};
use std::sync::mpsc::Sender;
pub struct FriendsTray {
    pub icon: Vec<ksni::Icon>,
    pub sender: Sender<Value>,
    pub enabled: bool,
    pub playing: bool,
    pub cozy: bool,
    pub shortcut: String,
    pub wake: Wake,
}
impl FriendsTray {
    fn send(&self, value: Value) {
        let _ = self.sender.send(value);
        self.wake.notify();
    }
}
fn item(label: &str, value: Value) -> MenuItem<FriendsTray> {
    StandardItem {
        label: label.into(),
        activate: Box::new(move |tray: &mut FriendsTray| tray.send(value.clone())),
        ..Default::default()
    }
    .into()
}
impl Tray for FriendsTray {
    fn id(&self) -> String {
        "mouse-friends".into()
    }
    fn title(&self) -> String {
        format!("Mouse Friends · {}", mouse_friends_core::EDITION_NAME)
    }
    fn icon_name(&self) -> String {
        "mouse-friends".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icon.clone()
    }
    fn activate(&mut self, _: i32, _: i32) {
        self.send(json!({"op":"settings"}));
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let glide = [("Responsive", 55), ("Smooth", 95), ("Floaty", 150)]
            .into_iter()
            .map(|(label, value)| item(label, json!({"op":"set","values":{"response_ms":value}})))
            .collect();
        let sizes = [("Tiny", 0.5), ("Small", 0.64), ("Medium", 0.8)]
            .into_iter()
            .map(|(label, value)| item(label, json!({"op":"set","values":{"scale":value}})))
            .collect();
        vec![
            item("Customize bee…", json!({"op":"settings"})),
            SubMenu {
                label: "Home".into(),
                submenu: vec![
                    item(
                        "Mansion mode",
                        json!({"op":"set","values":{"home_mode":"mansion"}}),
                    ),
                    item(
                        "Nostalgia mode",
                        json!({"op":"set","values":{"home_mode":"nostalgia"}}),
                    ),
                ],
                ..Default::default()
            }
            .into(),
            item("Resting place…", json!({"op":"rest-settings"})),
            item(
                &format!("Settle in · {}", self.shortcut),
                json!({"op":"park"}),
            ),
            item(
                if self.playing {
                    "Stop play mode"
                } else {
                    "Play together · double-tap shortcut"
                },
                json!({"op":"play"}),
            ),
            item(
                if self.cozy {
                    "Wake up together"
                } else {
                    "Tuck in together · click the bed"
                },
                json!({"op":"cozy"}),
            ),
            MenuItem::Separator,
            CheckmarkItem {
                label: "Companion follows cursor".into(),
                checked: self.enabled,
                activate: Box::new(|tray: &mut Self| {
                    tray.send(json!({"op":"set","values":{"enabled":!tray.enabled}}))
                }),
                ..Default::default()
            }
            .into(),
            SubMenu {
                label: "Glide".into(),
                submenu: glide,
                ..Default::default()
            }
            .into(),
            SubMenu {
                label: "Size".into(),
                submenu: sizes,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            item("Quit bee companion", json!({"op":"quit"})),
        ]
    }
}
pub fn spawn(
    sender: Sender<Value>,
    enabled: bool,
    shortcut: String,
    wake: Wake,
) -> Option<Handle<FriendsTray>> {
    let icon = mouse_friends_art::canvas::Pixmap::decode_png(include_bytes!(
        "../../../assets/mouse-friends.png"
    ))
    .ok()
    .map(|picture| {
        vec![ksni::Icon {
            width: picture.width() as i32,
            height: picture.height() as i32,
            data: picture
                .data()
                .chunks_exact(4)
                .flat_map(|p| [p[3], p[0], p[1], p[2]])
                .collect(),
        }]
    })
    .unwrap_or_default();
    FriendsTray {
        icon,
        sender,
        enabled,
        playing: false,
        cozy: false,
        shortcut,
        wake,
    }
    .spawn()
    .map_err(|e| eprintln!("Mouse Friends tray: {e}"))
    .ok()
}
