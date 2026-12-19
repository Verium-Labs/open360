//! Portable presets. Only the file format uses positional fields.
use crate::settings::{Values, valid};
use serde::Deserialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const MAX_PRESETS: usize = 12;
pub const MAX_NAME_CHARS: usize = 18;
pub const THUMBNAIL_LIMIT: usize = 150_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    pub values: Values,
    pub thumbnail: Option<String>,
}

impl Preset {
    pub fn new(name: impl Into<String>, values: Values) -> Self {
        Self {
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
        || list.iter().any(|p| {
            p.name.trim().is_empty()
                || p.name.chars().count() > MAX_NAME_CHARS
                || !valid(&p.values)
                || p.thumbnail
                    .as_ref()
                    .is_some_and(|pic| pic.len() >= THUMBNAIL_LIMIT)
        })
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Preset>, Error> {
    // Older files omit the third field entirely.
    #[derive(Deserialize)]
    struct Record(String, Values, #[serde(default)] Option<String>);

    let records: Vec<Record> = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    let list: Vec<_> = records
        .into_iter()
        .map(|Record(name, values, thumbnail)| Preset {
            name,
            values,
            thumbnail,
        })
        .collect();
    validate(&list)?;
    Ok(list)
}

fn path() -> io::Result<PathBuf> {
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
    select_file(folder)
}

fn select_file(folder: &Path) -> io::Result<PathBuf> {
    let current = folder.join("open360.presets.json");
    if !current.try_exists()? {
        for name in ["Open 360.presets.json", "Frame.presets.json"] {
            let legacy = folder.join(name);
            if legacy.is_file() {
                return Ok(legacy);
            }
        }
    }
    Ok(current)
}

fn read(path: &Path) -> Result<Vec<Preset>, Error> {
    match fs::read(path) {
        Ok(bytes) => parse(&bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

pub fn load() -> Result<Vec<Preset>, Error> {
    read(&path()?)
}

pub fn save(previous: &[Preset], next: &[Preset]) -> Result<(), Error> {
    replace(&path()?, previous, next)
}

fn replace(path: &Path, previous: &[Preset], next: &[Preset]) -> Result<(), Error> {
    validate(next)?;
    let records: Vec<_> = next
        .iter()
        .map(|p| (&p.name, &p.values, &p.thumbnail))
        .collect();
    let bytes = serde_json::to_vec_pretty(&records).map_err(|_| Error::Invalid)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp)?;
    let result = (|| -> Result<(), Error> {
        use std::io::Write;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        if read(path)? != previous {
            return Err(Error::Changed);
        }
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result?;
    if read(path)? != next {
        return Err(Error::Changed);
    }
    Ok(())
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
    fn legacy_preset_with_thumbnail_round_trips() {
        let dir = test_dir("legacy");
        let legacy = dir.join("Frame.presets.json");
        fs::write(
            &legacy,
            serde_json::to_vec(&[("Original", DEFAULT)]).unwrap(),
        )
        .unwrap();
        assert_eq!(select_file(&dir).unwrap(), legacy);
        let old = read(&legacy).unwrap();
        assert_eq!(old[0].thumbnail, None);
        let mut next = old.clone();
        next[0].thumbnail = Some("thumbnail".into());
        replace(&legacy, &old, &next).unwrap();
        assert_eq!(read(&legacy).unwrap(), next);
        let current = dir.join("open360.presets.json");
        fs::write(&current, "[]").unwrap();
        assert_eq!(select_file(&dir).unwrap(), current);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejected_saves_leave_original_intact() {
        let dir = test_dir("save");
        let path = select_file(&dir).unwrap();
        let original = [Preset::new("Desk", DEFAULT)];
        replace(&path, &[], &original).unwrap();
        let before = fs::read(&path).unwrap();
        let mut invalid = original.clone();
        invalid[0].thumbnail = Some("x".repeat(THUMBNAIL_LIMIT));
        assert!(matches!(
            replace(&path, &original, &invalid),
            Err(Error::Invalid)
        ));
        assert!(matches!(replace(&path, &[], &[]), Err(Error::Changed)));
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::write(&path, b"broken").unwrap();
        assert!(matches!(
            replace(&path, &[], &original),
            Err(Error::Invalid)
        ));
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
