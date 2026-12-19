use super::*;
use ::image::{ImageReader, imageops::FilterType};
use base64::{Engine as _, engine::general_purpose::STANDARD};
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
pub fn image(encoded: &str) -> Option<std::sync::Arc<gpui::Image>> {
    if encoded.len() > 150000 {
        return None;
    }
    let data = STANDARD.decode(encoded).ok()?;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n")
        || data.get(16..24) != Some(&[0, 0, 0, 144, 0, 0, 0, 144])
    {
        return None;
    }
    Some(std::sync::Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Png,
        data,
    )))
}
impl Open360 {
    pub fn assign(&mut self, i: usize, pic: Option<String>) {
        let mut next = self.presets.clone();
        next[i].2 = pic;
        self.persist(next);
    }
    pub fn choose(&mut self, i: usize, cx: &mut Context<Self>) {
        let entry = self.presets[i].clone();
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose image".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = dialog.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let thumb = cx
                .background_executor()
                .spawn(async move {
                    let metadata = fs::metadata(&path).ok()?;
                    if !metadata.is_file() || metadata.len() > 32 << 20 {
                        return None;
                    }
                    shrink(fs::read(path).ok()?)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.presets.get(i) != Some(&entry) {
                    return;
                }
                if let Some(pic) = thumb {
                    s.assign(i, Some(pic))
                } else {
                    s.status = "Choose a PNG, JPEG or WebP under 32 MB".into()
                }
                cx.notify();
            });
        })
        .detach();
    }
}
#[::core::prelude::v1::test]
fn thumbnail_roundtrip() {
    let result = shrink(include_bytes!("../assets/Open360.png").to_vec()).unwrap();
    assert!(image(&result).is_some());
    assert!(shrink(vec![1, 2, 3]).is_none());
}
