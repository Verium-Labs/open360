use super::{Open360, Ui};
use ::image::{ImageReader, imageops::FilterType};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsh_core::{element::ImageSrc, prelude::*};
use std::fs;
use std::io::Cursor;
pub fn shrink(data: Vec<u8>) -> Option<String> {
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(192 << 20);
    reader.limits(limits);
    let frame = reader.decode().ok()?;
    let size = frame.width().min(frame.height());
    let reduced = frame
        .crop_imm(
            (frame.width() - size) / 2,
            (frame.height() - size) / 2,
            size,
            size,
        )
        .resize_exact(144, 144, FilterType::Triangle);
    let mut png = Cursor::new(Vec::new());
    reduced.write_to(&mut png, ::image::ImageFormat::Png).ok()?;
    Some(STANDARD.encode(png.into_inner()))
}
pub fn image(encoded: &str) -> Option<ImageSrc> {
    if encoded.len() >= crate::presets::THUMBNAIL_LIMIT {
        return None;
    }
    let data = STANDARD.decode(encoded).ok()?;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n")
        || data.get(16..24) != Some(&[0, 0, 0, 144, 0, 0, 0, 144])
    {
        return None;
    }
    let pixels = ::image::load_from_memory_with_format(&data, ::image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    Some(ImageSrc::rgba(144, 144, pixels.into_raw()))
}
pub(super) fn thumbnails(app: &Open360) -> Vec<Option<ImageSrc>> {
    app.presets()
        .iter()
        .map(|p| p.thumbnail.as_deref().and_then(image))
        .collect()
}

pub fn choose(ui: Ui, i: usize) {
    let entry = ui.read(|s| s.presets()[i].clone());
    use nsh_core::file_dialog::{FileFilter, OpenDialog};
    let dialog = nsh_core::element::pick_paths(
        OpenDialog::files()
            .title(crate::ui::tr("Choose image"))
            .filter(FileFilter::new(
                crate::ui::tr("Images"),
                ["png", "jpg", "jpeg", "webp", "bmp"],
            )),
    );
    drop(spawn(async move {
        let path = match dialog.await {
            Ok(Some(paths)) => {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                path
            }
            Ok(None) => return,
            Err(_) => {
                ui.update(|s| s.status = "Could not open the image picker".into());
                return;
            }
        };
        let thumb = blocking(move || {
            let metadata = fs::metadata(&path).ok()?;
            if !metadata.is_file() || metadata.len() > 32 << 20 {
                return None;
            }
            shrink(fs::read(path).ok()?)
        })
        .await
        .ok()
        .flatten();
        ui.update(move |s| {
            if s.presets().get(i) != Some(&entry) {
                return;
            }
            if let Some(pic) = thumb {
                s.assign(i, Some(pic))
            } else {
                s.status = "Choose a PNG, JPEG, BMP or WebP under 32 MB".into();
            }
        });
    }));
}
#[::core::prelude::v1::test]
fn thumbnail_roundtrip() {
    let result = shrink(include_bytes!("../../assets/Open360.png").to_vec()).unwrap();
    assert!(image(&result).is_some());
    assert!(shrink(vec![1, 2, 3]).is_none());
}

#[::core::prelude::v1::test]
fn demo_thumbnail_cache_tracks_assignment_and_removal() {
    let mut app = Open360::new(true);
    let initial = app.presets_revision();
    let picture = shrink(include_bytes!("../../assets/Open360.png").to_vec()).unwrap();
    app.assign(0, Some(picture));
    let assigned = app.presets_revision();
    assert_ne!(assigned, initial);
    assert!(thumbnails(&app)[0].is_some());

    app.assign(0, None);
    assert_ne!(app.presets_revision(), assigned);
    assert!(thumbnails(&app)[0].is_none());
}
