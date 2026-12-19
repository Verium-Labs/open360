use anyhow::{Context as _, Result, ensure};
use gpui::{
    AtlasBackend, AtlasKey, AtlasState, AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds,
    DevicePixels, PlatformAtlas, Point, Size, TileId,
};
use std::{borrow::Cow, collections::HashMap, sync::Mutex};

#[derive(Default)]
pub(crate) struct CpuAtlas {
    state: Mutex<AtlasState<Tiles>>,
}

#[derive(Default)]
struct Tiles {
    next_index: u32,
    data: HashMap<AtlasTextureId, Box<[u8]>>,
}

impl CpuAtlas {
    /// Supplies packed 8-bit coverage or premultiplied BGRA for synchronous drawing.
    /// Cached scenes may still refer to removed tiles. Skip these sprites.
    pub(crate) fn with_tile(&self, tile: AtlasTile, f: impl FnOnce(&[u8], usize, usize)) {
        let state = self.state.lock().unwrap();
        if let Some(bytes) = state.backend.data.get(&tile.texture_id) {
            let size = tile.bounds.size;
            f(bytes, size.width.0 as usize, size.height.0 as usize);
        }
    }
}

impl PlatformAtlas for CpuAtlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        self.state.lock().unwrap().get_or_insert_with(key, build)
    }

    fn remove(&self, key: &AtlasKey) {
        self.state.lock().unwrap().remove(key);
    }

    fn remove_where(&self, predicate: &mut dyn FnMut(&AtlasKey) -> bool) {
        self.state.lock().unwrap().remove_where(predicate);
    }

    fn texture_bytes(&self, texture_id: AtlasTextureId) -> usize {
        self.state.lock().unwrap().texture_bytes(texture_id)
    }

    fn take_glyphs_invalidated(&self) -> bool {
        self.state.lock().unwrap().glyphs_invalidated_flag().take()
    }
}

impl AtlasBackend for Tiles {
    fn insert(
        &mut self,
        kind: AtlasTextureKind,
        _is_image: bool,
        size: Size<DevicePixels>,
        bytes: &[u8],
    ) -> Result<AtlasTile> {
        let (w, h) = (size.width.0, size.height.0);
        ensure!(
            (1..=16384).contains(&w) && (1..=16384).contains(&h),
            "invalid tile dimensions"
        );
        let channels = match kind {
            AtlasTextureKind::Monochrome => 1,
            AtlasTextureKind::Polychrome => 4,
            AtlasTextureKind::Subpixel => anyhow::bail!("subpixel tiles unsupported on macOS"),
        };
        ensure!(
            bytes.len() == w as usize * h as usize * channels,
            "invalid tile data length"
        );
        // Never reuse IDs. A stale scene must not draw a newer tile in its place.
        let index = self.next_index;
        self.next_index = index
            .checked_add(1)
            .context("CPU atlas ID range exhausted")?;
        let texture_id = AtlasTextureId { index, kind };
        let mut pixels = Box::<[u8]>::from(bytes);
        if kind == AtlasTextureKind::Polychrome {
            for pixel in pixels.chunks_exact_mut(4) {
                let alpha = pixel[3] as u16;
                for c in &mut pixel[..3] {
                    *c = ((*c as u16 * alpha + 127) / 255) as u8;
                }
            }
        }
        self.data.insert(texture_id, pixels);
        Ok(AtlasTile {
            texture_id,
            tile_id: TileId(0),
            padding: 0,
            bounds: Bounds {
                origin: Point::default(),
                size,
            },
        })
    }

    fn remove(&mut self, tile: AtlasTile) {
        self.data.remove(&tile.texture_id);
    }

    fn texture_bytes(&self, texture_id: AtlasTextureId) -> usize {
        self.data.get(&texture_id).map_or(0, |bytes| bytes.len())
    }
}
