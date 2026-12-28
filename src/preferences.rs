//! Per-user preferences are separate from scenes and thumbnails.
use crate::ui::hotkeys::Bindings;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, fs, io, path::PathBuf};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    Dark,
    Light,
    #[default]
    Auto,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StickStyle {
    #[default]
    Matte,
    Soft,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub language: String,
    pub theme: Theme,
    pub stick_style: StickStyle,
    pub screenshots: PathBuf,
    pub recordings: PathBuf,
    pub format: String,
    pub microphone: String,
    pub hotkeys: Bindings,
    /// Display ID and toolbar origin in screen points.
    pub toolbar_position: Option<(u64, f32, f32)>,
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

impl Default for Preferences {
    fn default() -> Self {
        let desktop = home().join("Desktop");
        let folder = if desktop.is_dir() { desktop } else { home() };
        Self {
            language: "en".into(),
            theme: Theme::Auto,
            stick_style: StickStyle::default(),
            screenshots: folder.clone(),
            recordings: folder,
            format: "mp4".into(),
            microphone: String::new(),
            hotkeys: Bindings::default(),
            toolbar_position: None,
        }
    }
}

pub(crate) fn data_dir() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(home);
    #[cfg(not(windows))]
    let base = home().join("Library/Application Support");
    base.join("Open360 Link")
}

fn path() -> PathBuf {
    data_dir().join("preferences.json")
}

thread_local! {
    static PREFS: RefCell<Preferences> = RefCell::new(fs::read(path()).ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default());
}

pub fn get() -> Preferences {
    PREFS.with_borrow(Clone::clone)
}
pub fn language() -> String {
    PREFS.with_borrow(|p| p.language.clone())
}
pub fn theme() -> Theme {
    PREFS.with_borrow(|p| p.theme)
}

pub fn update(change: impl FnOnce(&mut Preferences)) {
    let result = PREFS.with_borrow_mut(|p| {
        change(p);
        save(p)
    });
    if let Err(e) = result {
        eprintln!("Cannot save preferences: {e}");
    }
}

fn save(p: &Preferences) -> io::Result<()> {
    let path = path();
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_vec_pretty(p)?)?;
    fs::rename(tmp, path)
}

#[test]
fn defaults_follow_system_and_preferences_round_trip() {
    let mut prefs: Preferences = serde_json::from_str("{}").unwrap();
    assert!(prefs.theme == Theme::Auto);
    assert_eq!(prefs.format, "mp4");
    assert!(prefs.stick_style == StickStyle::Matte);
    prefs.stick_style = StickStyle::Soft;
    prefs.theme = Theme::Light;
    prefs.language = "zh".to_owned();
    prefs.screenshots = PathBuf::from("照片");
    let restored: Preferences =
        serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
    assert!(restored.stick_style == StickStyle::Soft);
    assert!(restored.theme == Theme::Light);
    assert_eq!(restored.language, "zh");
    assert_eq!(restored.screenshots, prefs.screenshots);
    assert!(restored.hotkeys == prefs.hotkeys);
}
