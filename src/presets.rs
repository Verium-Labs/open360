//! Versioned per-user scenes. Positional records are only read during migration.
use crate::settings::{Values, valid};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    hash::{BuildHasher, RandomState},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const MAX_PRESETS: usize = 12;
pub const MAX_NAME_CHARS: usize = 18;
pub const THUMBNAIL_LIMIT: usize = 150_000;

pub fn thumbnail_header_valid(data: &[u8]) -> bool {
    data.len() < THUMBNAIL_LIMIT
        && data.starts_with(b"\x89PNG\r\n\x1a\n")
        && data.get(16..24) == Some(&[0, 0, 0, 144, 0, 0, 0, 144])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub values: Values,
    pub thumbnail: Option<Vec<u8>>,
}

impl Preset {
    pub fn new(name: impl Into<String>, values: Values) -> Self {
        Self {
            id: format!("{:016x}", RandomState::new().hash_one(())),
            name: name.into(),
            values,
            thumbnail: None,
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Invalid,
    Changed,
    Io(io::Error),
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn validate(list: &[Preset]) -> Result<(), Error> {
    if list.len() > MAX_PRESETS
        || list.iter().enumerate().any(|(i, p)| {
            p.id.len() != 16
                || !p.id.bytes().all(|c| c.is_ascii_hexdigit())
                || list[..i].iter().any(|other| other.id == p.id)
                || p.name.trim().is_empty()
                || p.name.chars().count() > MAX_NAME_CHARS
                || !valid(&p.values)
                || p.thumbnail
                    .as_ref()
                    .is_some_and(|pic| !thumbnail_header_valid(pic))
        })
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Preset>, Error> {
    #[derive(Deserialize)]
    struct Record(String, Values, #[serde(default)] Option<String>);
    let records: Vec<Record> = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    let mut list = Vec::new();
    for Record(name, values, encoded) in records {
        let mut preset = Preset::new(name, values);
        if let Some(text) = encoded {
            if text.len() >= THUMBNAIL_LIMIT {
                return Err(Error::Invalid);
            }
            preset.thumbnail = Some(STANDARD.decode(text).map_err(|_| Error::Invalid)?);
        }
        list.push(preset);
    }
    validate(&list)?;
    Ok(list)
}

const KEYS: [&str; crate::settings::COUNT] = [
    "pan",
    "tilt",
    "zoom",
    "exposure",
    "iso",
    "shutter",
    "exposureCompensation",
    "whiteBalance",
    "temperature",
    "brightness",
    "contrast",
    "saturation",
    "sharpness",
    "autoFocus",
    "antiFlicker",
    "hdr",
    "focus",
];

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    scenes: Vec<Scene>,
}

#[derive(Serialize, Deserialize)]
struct Scene {
    id: String,
    name: String,
    settings: BTreeMap<String, i32>,
    thumbnail: Option<String>,
}

// Immutable filenames let the previous JSON keep referencing its original
// images until the atomic rename, even when replacing a thumbnail.
fn filename(png: &[u8]) -> String {
    use std::fmt::Write;
    let mut name = String::with_capacity(68);
    for byte in Sha256::digest(png) {
        write!(name, "{byte:02x}").unwrap();
    }
    name.push_str(".png");
    name
}

fn read(dir: &Path) -> Result<Vec<Preset>, Error> {
    let path = dir.join("scenes.json");
    if !path.try_exists()? {
        return Ok(Vec::new());
    }
    let doc: Document = serde_json::from_slice(&fs::read(path)?).map_err(|_| Error::Invalid)?;
    if doc.version != 1 || doc.scenes.len() > MAX_PRESETS {
        return Err(Error::Invalid);
    }
    let mut list = Vec::new();
    for scene in doc.scenes {
        let mut values = [0; KEYS.len()];
        for (value, key) in values.iter_mut().zip(KEYS) {
            *value = *scene.settings.get(key).ok_or(Error::Invalid)?;
        }
        let mut preset = Preset {
            id: scene.id,
            name: scene.name,
            values,
            thumbnail: None,
        };
        if let Some(file) = scene.thumbnail {
            let hash = file.strip_suffix(".png").ok_or(Error::Invalid)?;
            if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err(Error::Invalid);
            }
            let path = dir.join("thumbnails").join(&file);
            if path.try_exists()? {
                if fs::metadata(&path)?.len() >= THUMBNAIL_LIMIT as u64 {
                    return Err(Error::Invalid);
                }
                let data = fs::read(path)?;
                if filename(&data) != file {
                    return Err(Error::Invalid);
                }
                preset.thumbnail = Some(data);
            }
        }
        list.push(preset);
    }
    validate(&list)?;
    Ok(list)
}

fn legacy_folder() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let mut folder = exe
        .parent()
        .ok_or_else(|| io::Error::other("Missing executable folder"))?;
    if cfg!(target_os = "macos") && folder.ends_with("Contents/MacOS") {
        folder = folder
            .ancestors()
            .nth(3)
            .ok_or_else(|| io::Error::other("Missing app folder"))?;
    }
    Ok(folder.to_owned())
}

fn lock(dir: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(dir)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("scenes.lock"))?;
    file.lock()?;
    Ok(file)
}

fn load_from(dir: &Path, beside: &Path) -> Result<Vec<Preset>, Error> {
    let _lock = lock(dir)?;
    if dir.join("scenes.json").try_exists()? {
        return read(dir);
    }
    for folder in [dir, beside] {
        for name in [
            "open360.presets.json",
            "Open 360.presets.json",
            "Frame.presets.json",
        ] {
            let path = folder.join(name);
            if path.try_exists()? {
                let list = parse(&fs::read(path)?)?;
                replace(dir, &[], &list)?;
                return Ok(list);
            }
        }
    }
    Ok(Vec::new())
}

pub fn load() -> Result<Vec<Preset>, Error> {
    load_from(&crate::preferences::data_dir(), &legacy_folder()?)
}

pub fn save(previous: &[Preset], next: &[Preset]) -> Result<(), Error> {
    let dir = crate::preferences::data_dir();
    let _lock = lock(&dir)?;
    replace(&dir, previous, next)
}

fn replace(dir: &Path, previous: &[Preset], next: &[Preset]) -> Result<(), Error> {
    validate(next)?;
    if read(dir)? != previous {
        return Err(Error::Changed);
    }
    let images = dir.join("thumbnails");
    let mut scenes = Vec::new();
    for p in next {
        let thumbnail = p.thumbnail.as_deref().map(filename);
        if let (Some(data), Some(file)) = (&p.thumbnail, &thumbnail) {
            fs::create_dir_all(&images)?;
            let path = images.join(file);
            if !path.try_exists()? {
                atomic_write(&path, data)?;
            } else if fs::read(&path)? != *data {
                return Err(Error::Changed);
            }
        }
        scenes.push(Scene {
            id: p.id.clone(),
            name: p.name.clone(),
            thumbnail,
            settings: KEYS.map(String::from).into_iter().zip(p.values).collect(),
        });
    }
    let doc = Document { version: 1, scenes };
    let bytes = serde_json::to_vec_pretty(&doc).map_err(|_| Error::Invalid)?;
    atomic_write(&dir.join("scenes.json"), &bytes)?;
    for png in previous.iter().filter_map(|p| p.thumbnail.as_deref()) {
        let old = filename(png);
        if !doc
            .scenes
            .iter()
            .any(|s| s.thumbnail.as_ref() == Some(&old))
        {
            let _ = fs::remove_file(images.join(old));
        }
    }
    Ok(())
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp)?;
    let result = (|| -> io::Result<()> {
        use std::io::Write;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
#[cfg(test)]
pub(crate) fn test_thumbnail() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(144, 144)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::DEFAULT;

    #[test]
    fn validate_presets() {
        let mut values = DEFAULT;
        values[2] = 401;
        let bytes = serde_json::to_vec(&[("Stand", values, None::<String>)]).unwrap();
        assert!(parse(&bytes).is_err());
        assert!(parse(b"{}").is_err());
        assert!(validate(&[Preset::new("   ", DEFAULT)]).is_err());
        assert!(validate(&[Preset::new("é".repeat(MAX_NAME_CHARS), DEFAULT)]).is_ok());
        assert!(validate(&[Preset::new("é".repeat(MAX_NAME_CHARS + 1), DEFAULT)]).is_err());
        assert!(validate(&vec![Preset::new("Desk", DEFAULT); MAX_PRESETS + 1]).is_err());
    }

    #[test]
    fn migration_preserves_original_and_shares_images() {
        let beside = test_dir("legacy");
        let dir = beside.join("data");
        let legacy = beside.join("Frame.presets.json");
        let data = test_thumbnail();
        let bytes = serde_json::to_vec(&[("Original", DEFAULT, STANDARD.encode(&data))]).unwrap();
        fs::write(&legacy, &bytes).unwrap();
        let old = load_from(&dir, &beside).unwrap();
        assert_eq!(fs::read(&legacy).unwrap(), bytes);
        let path = dir.join("scenes.json");
        let doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(doc["version"], 1);
        assert_eq!(doc["scenes"][0]["settings"]["zoom"], 100);
        let image = dir.join("thumbnails").join(filename(&data));
        assert_eq!(fs::read(&image).unwrap(), data);
        let mut next = old.clone();
        next[0].name = "Renamed".into();
        let mut second = Preset::new("Other", DEFAULT);
        second.thumbnail = Some(data);
        next.push(second);
        replace(&dir, &old, &next).unwrap();
        assert_eq!(load_from(&dir, &beside).unwrap(), next);
        replace(&dir, &next, &next[1..]).unwrap();
        assert!(image.exists());
        replace(&dir, &next[1..], &[]).unwrap();
        assert!(!image.exists());
        assert!(load_from(&dir, &beside).unwrap().is_empty());
        fs::remove_dir_all(beside).unwrap();
    }

    #[test]
    fn concurrent_migrations_agree_and_invalid_paths_are_rejected() {
        let dir = test_dir("parallel");
        fs::write(
            dir.join("open360.presets.json"),
            serde_json::to_vec(&[("Desk", DEFAULT)]).unwrap(),
        )
        .unwrap();
        std::thread::scope(|scope| {
            let first = scope.spawn(|| load_from(&dir, &dir).unwrap());
            assert_eq!(load_from(&dir, &dir).unwrap(), first.join().unwrap());
        });
        let path = dir.join("scenes.json");
        let mut doc: Document = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        doc.version = 2;
        fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
        assert!(matches!(load_from(&dir, &dir), Err(Error::Invalid)));
        doc.version = 1;
        doc.scenes[0].thumbnail = Some("../outside.png".into());
        fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
        assert!(matches!(read(&dir), Err(Error::Invalid)));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejected_migration_can_be_retried() {
        let dir = test_dir("retry");
        let path = dir.join("open360.presets.json");
        fs::write(&path, b"broken").unwrap();
        assert!(load_from(&dir, &dir).is_err());
        assert!(!dir.join("scenes.json").exists());
        fs::write(&path, serde_json::to_vec(&[("Desk", DEFAULT)]).unwrap()).unwrap();
        assert_eq!(load_from(&dir, &dir).unwrap()[0].thumbnail, None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejected_saves_leave_original_intact() {
        let dir = test_dir("save");
        let path = dir.join("scenes.json");
        let original = [Preset::new("Desk", DEFAULT)];
        replace(&dir, &[], &original).unwrap();
        let before = fs::read(&path).unwrap();
        let mut invalid = original.clone();
        invalid[0].thumbnail = Some(vec![0; THUMBNAIL_LIMIT]);
        assert!(matches!(
            replace(&dir, &original, &invalid),
            Err(Error::Invalid)
        ));
        assert!(matches!(replace(&dir, &[], &[]), Err(Error::Changed)));
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::write(&path, b"broken").unwrap();
        assert!(matches!(replace(&dir, &[], &original), Err(Error::Invalid)));
        assert_eq!(fs::read(&path).unwrap(), b"broken");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("open360-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        dir
    }
}
