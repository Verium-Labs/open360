// Open 360's limited GPUI primitive set rendered with Core Animation.
// Scene coordinates are physical pixels. AppKit performs composition.
use crate::atlas::CpuAtlas;
use gpui::{
    AtlasTile, Bounds, DevicePixels, Hsla, PrimitiveBatch as Batch, Rgba, ScaledPixels, Scene, Size,
};
use std::{ffi::c_void, sync::Arc};
pub type Context = ();
pub struct Renderer {
    root: *mut c_void,
    atlas: Arc<CpuAtlas>,
    transaction: bool,
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl From<Bounds<ScaledPixels>> for Rect {
    fn from(b: Bounds<ScaledPixels>) -> Self {
        Self {
            x: b.origin.x.0,
            y: b.origin.y.0,
            w: b.size.width.0,
            h: b.size.height.0,
        }
    }
}
#[repr(C)]
#[derive(Default)]
struct Item {
    rect: Rect,
    clip: Rect,
    radius: f32,
    border: f32,
    shadow: f32,
    opacity: f32,
    fill: u32,
    stroke: u32,
    kind: u32,
    id: u32,
}
unsafe extern "C" {
    fn o360_layer() -> *mut c_void;
    fn o360_release(root: *mut c_void);
    fn o360_begin(root: *mut c_void);
    fn o360_item(root: *mut c_void, item: &Item, bytes: *const u8, w: usize, h: usize);
    fn o360_end(root: *mut c_void);
}
pub fn new_renderer(_: Context, _: bool, _: bool) -> anyhow::Result<Renderer> {
    Ok(Renderer {
        root: unsafe { o360_layer() },
        atlas: Arc::default(),
        transaction: false,
    })
}
impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe { o360_release(self.root) }
    }
}
fn color(c: Hsla) -> u32 {
    Rgba::from(c).into()
}
impl Renderer {
    pub fn layer_ptr(&self) -> *mut c_void {
        self.root
    }
    pub fn sprite_atlas(&self) -> &Arc<CpuAtlas> {
        &self.atlas
    }
    pub fn destroy(&self) {}
    pub fn update_transparency(&mut self, _: bool) {}
    pub fn update_drawable_size(&mut self, _: Size<DevicePixels>) {}
    pub fn set_presents_with_transaction(&mut self, t: bool) {
        self.transaction = t;
    }
    pub fn presents_with_transaction(&self) -> bool {
        self.transaction
    }
    fn paint(&self, item: Item) {
        unsafe { o360_item(self.root, &item, std::ptr::null(), 0, 0) }
    }
    fn sprite(&self, tile: AtlasTile, mut item: Item) {
        item.id = tile.texture_id.index;
        self.atlas.with_tile(tile, |bytes, w, h| unsafe {
            o360_item(self.root, &item, bytes.as_ptr(), w, h)
        });
    }
    pub fn draw(&self, scene: &Scene) {
        unsafe { o360_begin(self.root) };
        for batch in scene.batches() {
            match batch {
                Batch::Quads(r) => {
                    for q in &scene.quads[r] {
                        let mut item = Item {
                            rect: q.bounds.into(),
                            clip: q.content_mask.bounds.into(),
                            radius: q.corner_radii.top_left.0,
                            opacity: 1.,
                            stroke: color(q.border_color),
                            ..Default::default()
                        };
                        // The preview background is the sole gradient in the controller.
                        if let Some(bg) = q.background.as_solid() {
                            item.fill = color(bg)
                        } else {
                            item.kind = 3;
                        }
                        let b = q.border_widths;
                        if b.top == b.bottom && b.top == b.left && b.top == b.right {
                            item.border = b.top.0;
                            self.paint(item)
                        } else {
                            let line = Item {
                                rect: Rect {
                                    h: b.top.0,
                                    ..item.rect
                                },
                                clip: item.clip,
                                fill: item.stroke,
                                opacity: 1.,
                                ..Default::default()
                            };
                            self.paint(item);
                            self.paint(line);
                        }
                    }
                }
                Batch::Shadows(r) => {
                    for q in &scene.shadows[r] {
                        self.paint(Item {
                            rect: q.shape_bounds.into(),
                            clip: q.content_mask.bounds.into(),
                            radius: q.shape_corner_radii.top_left.0,
                            shadow: q.blur_radius.0,
                            fill: color(q.color),
                            opacity: 1.,
                            ..Default::default()
                        })
                    }
                }
                Batch::MonochromeSprites { range, .. } => {
                    for q in &scene.monochrome_sprites[range] {
                        self.sprite(
                            q.tile,
                            Item {
                                rect: q.bounds.into(),
                                clip: q.content_mask.bounds.into(),
                                kind: 1,
                                fill: color(q.color),
                                opacity: 1.,
                                ..Default::default()
                            },
                        )
                    }
                }
                Batch::PolychromeSprites { range, .. } => {
                    for q in &scene.polychrome_sprites[range] {
                        self.sprite(
                            q.tile,
                            Item {
                                rect: q.bounds.into(),
                                clip: q.content_mask.bounds.into(),
                                kind: 2,
                                radius: q.corner_radii.top_left.0,
                                opacity: q.opacity,
                                ..Default::default()
                            },
                        )
                    }
                }
                _ => debug_assert!(false, "unsupported Open 360 primitive"),
            }
        }
        unsafe { o360_end(self.root) }
    }
}
