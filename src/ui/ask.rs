//! Asks for a file, in the system's own window and on a thread of its own:
//! the host goes on meanwhile.

use crate::file::KINDS;
use crate::library::EXT;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Shared {
    file: Mutex<Option<PathBuf>>,
    trouble: Mutex<Option<String>>,
    open: AtomicBool,
    stop: AtomicBool,
}

#[derive(Default)]
pub struct Ask {
    shared: Arc<Shared>,
}

/// Every kind of file it can do something with.
fn kinds() -> Vec<&'static str> {
    KINDS.into_iter().chain([EXT]).collect()
}

impl Ask {
    pub fn open(&mut self, window: &egui::Context) {
        if self.shared.open.swap(true, Ordering::AcqRel) {
            return;
        }
        let (s, w) = (self.shared.clone(), window.clone());
        let work = move || {
            match choose(&s.stop) {
                Ok(Some(f)) => {
                    if let Ok(mut x) = s.file.lock() {
                        *x = Some(f);
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    if let Ok(mut x) = s.trouble.lock() {
                        *x = Some(e);
                    }
                }
            }
            s.open.store(false, Ordering::Release);
            w.request_repaint();
        };
        if std::thread::Builder::new().name("tonbau-ask".into()).spawn(work).is_err() {
            self.shared.open.store(false, Ordering::Release);
        }
    }

    /// The file, once, when there is one.
    pub fn answer(&self) -> Option<PathBuf> {
        self.shared.file.lock().ok()?.take()
    }

    pub fn trouble(&self) -> Option<String> {
        self.shared.trouble.lock().ok()?.take()
    }
}

impl Drop for Ask {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
    }
}

/// Somewhere that exists.
fn start() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).filter(|p| p.is_absolute() && p.is_dir())?;
    let music = home.join("Music");
    Some(if music.is_dir() { music } else { home })
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn choose(_: &AtomicBool) -> Result<Option<PathBuf>, String> {
    let mut d = rfd::AsyncFileDialog::new().set_title("A sound to learn").add_filter("Sounds", &kinds());
    if let Some(s) = start() {
        d = d.set_directory(s);
    }
    Ok(pollster::block_on(d.pick_file()).map(|f| f.path().to_owned()))
}

/// On Linux whatever the desktop has: a process of its own, and nothing of it
/// stays in the host.
#[cfg(target_os = "linux")]
fn choose(stop: &AtomicBool) -> Result<Option<PathBuf>, String> {
    use std::process::{Command, Stdio};
    let from = start().unwrap_or_else(|| "/".into());
    let stars: Vec<String> = kinds().iter().map(|k| format!("*.{k}")).collect();
    let mut kde = Command::new("kdialog");
    kde.arg("--title").arg("A sound to learn").arg("--getopenfilename").arg(&from).arg(format!("Sounds ({})", stars.join(" ")));
    let mut gnome = Command::new("zenity");
    gnome.arg("--file-selection").arg("--title=A sound to learn").arg(format!("--filename={}/", from.display())).arg(format!("--file-filter=Sounds | {}", stars.join(" ")));
    let on_kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"));
    for mut c in if on_kde { [kde, gnome] } else { [gnome, kde] } {
        let Ok(mut child) = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { continue };
        loop {
            if stop.load(Ordering::Acquire) {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(40)),
                Err(_) => return Ok(None),
            }
        }
        let out = child.wait_with_output().map(|o| String::from_utf8_lossy(&o.stdout).trim_end_matches('\n').to_owned()).unwrap_or_default();
        return Ok((!out.is_empty()).then(|| out.into()));
    }
    Err("I need zenity or kdialog to ask for a file.".into())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn choose(_: &AtomicBool) -> Result<Option<PathBuf>, String> {
    let _ = (start(), kinds());
    Err("There is no way to ask for a file here.".into())
}
