use anyhow::{Context, Result, ensure};
use mouse_friends_core::image::spider_pixel;
use std::{fs, os::unix::fs::symlink, path::PathBuf, process::Command};
pub const NAME: &str = "MouseFriendsSpider";
pub fn current() -> String {
    Command::new("kreadconfig6")
        .args([
            "--file",
            "kcminputrc",
            "--group",
            "Mouse",
            "--key",
            "cursorTheme",
        ])
        .output()
        .ok()
        .and_then(|v| String::from_utf8(v.stdout).ok())
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "Breeze_Light".into())
}
pub fn apply(name: &str) -> Result<()> {
    let output = Command::new("plasma-apply-cursortheme")
        .arg(name)
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}
fn word(data: &[u8], offset: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        data.get(offset..offset + 4)
            .context("Invalid cursor file")?
            .try_into()?,
    ))
}
pub fn build(base: &str) -> Result<()> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let target = home.join(".icons").join(NAME);
    let marker = target.join("spider-v2");
    if fs::read_to_string(&marker).is_ok_and(|v| v.trim() == base) {
        return Ok(());
    }
    let source = [
        home.join(".icons"),
        home.join(".local/share/icons"),
        PathBuf::from("/usr/share/icons"),
    ]
    .into_iter()
    .map(|p| p.join(base).join("cursors"))
    .find(|p| p.is_dir())
    .context("The previous cursor theme cannot be found")?;
    let cursors = target.join("cursors");
    fs::create_dir_all(&cursors)?;
    for entry in fs::read_dir(&cursors)? {
        let path = entry?.path();
        if path.is_file() || path.is_symlink() {
            fs::remove_file(path)?;
        }
    }
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let source = entry.path();
        let dest = cursors.join(entry.file_name());
        if source.is_symlink() {
            let canonical = fs::canonicalize(&source)?;
            symlink(canonical.file_name().context("Invalid cursor alias")?, dest)?;
            continue;
        }
        let mut data = fs::read(&source)?;
        if data.get(..4) != Some(b"Xcur") {
            continue;
        }
        let header = word(&data, 4)? as usize;
        let count = word(&data, 12)? as usize;
        ensure!(count < 65536, "Invalid cursor index");
        for index in 0..count {
            let toc = header + index * 12;
            let kind = word(&data, toc)?;
            let size = word(&data, toc + 4)?;
            let pos = word(&data, toc + 8)? as usize;
            if kind != 0xfffd0002 {
                continue;
            }
            let length = word(&data, pos)? as usize;
            let width = word(&data, pos + 16)?;
            let height = word(&data, pos + 20)?;
            ensure!(
                width > 0 && u64::from(width) * u64::from(height) <= 1024 * 1024,
                "Cursor frame too large"
            );
            for index in 0..width * height {
                let offset = pos + length + index as usize * 4;
                let pixel = spider_pixel(word(&data, offset)?, index % width, index / width, size);
                data[offset..offset + 4].copy_from_slice(&pixel.to_le_bytes());
            }
        }
        fs::write(dest, data)?;
    }
    fs::write(
        target.join("index.theme"),
        format!("[Icon Theme]\nName=Mouse Friends Spider — Purple and Black\nInherits={base}\n"),
    )?;
    fs::write(marker, format!("{base}\n"))?;
    Ok(())
}
pub struct CursorTheme {
    display: *mut x11_dl::xlib::Display,
    xlib: x11_dl::xlib::Xlib,
    xcursor: x11_dl::xcursor::Xcursor,
    pub id: u32,
    loaded: String,
}
impl CursorTheme {
    pub fn new() -> Result<Self> {
        let xlib = x11_dl::xlib::Xlib::open()?;
        let xcursor = x11_dl::xcursor::Xcursor::open()?;
        let display = unsafe { (xlib.XOpenDisplay)(std::ptr::null()) };
        ensure!(!display.is_null(), "Cannot load window cursors");
        Ok(Self {
            display,
            xlib,
            xcursor,
            id: 0,
            loaded: String::new(),
        })
    }
    pub fn update(&mut self, name: &str) -> Result<()> {
        if self.loaded == name {
            return Ok(());
        }
        let name_c = std::ffi::CString::new(name)?;
        let size = Command::new("kreadconfig6")
            .args([
                "--file",
                "kcminputrc",
                "--group",
                "Mouse",
                "--key",
                "cursorSize",
            ])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|v| v.trim().parse::<i32>().ok())
            .filter(|&size| size > 0);
        unsafe {
            (self.xcursor.XcursorSetTheme)(self.display, name_c.as_ptr());
            // KDE's automatic size is published to Xwayland via Xcursor resources.
            // Leave Xcursor's default in place unless KDE specifies a size.
            if let Some(size) = size {
                (self.xcursor.XcursorSetDefaultSize)(self.display, size);
            }
            let next = (self.xcursor.XcursorLibraryLoadCursor)(self.display, c"left_ptr".as_ptr());
            (self.xlib.XSync)(self.display, 0);
            if self.id != 0 {
                (self.xlib.XFreeCursor)(self.display, self.id as u64);
            }
            self.id = next as u32;
        }
        self.loaded = name.into();
        Ok(())
    }
}
impl Drop for CursorTheme {
    fn drop(&mut self) {
        unsafe {
            if self.id != 0 {
                (self.xlib.XFreeCursor)(self.display, self.id as u64);
            }
            (self.xlib.XCloseDisplay)(self.display);
        }
    }
}
