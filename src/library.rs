//! The sounds it knows from the start, built in, and the ones in the
//! player's own folder. The first are written by `tools/factory.sh`.

use crate::model::Model;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

include!("factory_files.rs");

/// What a file of ours is called at the end.
pub const EXT: &str = "timbre";

pub fn factory() -> &'static [Arc<Model>] {
    static LIST: OnceLock<Vec<Arc<Model>>> = OnceLock::new();
    LIST.get_or_init(|| FILES.iter().filter_map(|b| Model::read(b)).map(Arc::new).collect())
}

/// Where the player's own sounds live.
pub fn folder() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "APPDATA" } else { "HOME" }).map(PathBuf::from).filter(|p| p.is_absolute())?;
    Some(if cfg!(target_os = "macos") {
        home.join("Library/Audio/Presets/Jardim Sonoro/Timbre")
    } else if cfg!(windows) {
        home.join("Jardim Sonoro/Timbre")
    } else {
        home.join(".local/share/Jardim Sonoro/Timbre")
    })
}

/// Every sound in a folder, by name.
pub fn yours(folder: &Path) -> Vec<Arc<Model>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(EXT))).collect()).unwrap_or_default();
    files.sort();
    files.truncate(2000);
    files
        .into_iter()
        .filter(|f| f.metadata().is_ok_and(|m| m.len() < 1 << 17))
        .filter_map(|f| {
            let mut m = Model::read(&std::fs::read(&f).ok()?)?;
            if m.name.is_empty() {
                m.name = f.file_stem()?.to_string_lossy().into_owned();
            }
            Some(Arc::new(m))
        })
        .collect()
}

/// A name that every disk will take.
fn file_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c }).take(80).collect();
    let s = s.trim().trim_start_matches('.').trim_end_matches('.').trim().to_owned();
    if s.is_empty() { "Nameless".into() } else { s }
}

/// Writes a sound under its own name. An older one of the same name gives
/// way.
pub fn save(folder: &Path, m: &Model) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let path = folder.join(format!("{}.{EXT}", file_name(&m.name)));
    // Whole or not at all.
    let part = path.with_extension("part");
    std::fs::write(&part, m.write())?;
    std::fs::rename(&part, &path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_comes_back() {
        let dir = std::env::temp_dir().join(format!("timbre-lib-{}", std::process::id()));
        let m = Model { name: "../../A: \"Name\"?".into(), ..Model::default() };
        let path = save(&dir, &m).expect("saved");
        assert_eq!(path.parent(), Some(dir.as_path()), "{path:?} is somewhere else");
        std::fs::write(dir.join("junk.timbre"), [0xFF, 0xFE, 0]).expect("junk");
        let all = yours(&dir);
        assert_eq!(all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), [m.name.as_str()]);
        std::fs::remove_dir_all(&dir).expect("tidy");
        assert!(yours(&dir).is_empty());
    }

    #[test]
    fn the_factory_is_complete() {
        assert_eq!(factory().len(), FILES.len());
        assert!(factory().iter().all(|m| !m.name.is_empty()));
    }
}
