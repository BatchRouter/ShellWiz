//! Resolve distinct app identities separately from action icons and Wiz marks.
//! Each cached image is rendered at its destination's physical size.
use crate::catalog::{Entry, Kind};
use eframe::egui::{
    Color32, ColorImage, Context, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2,
    pos2,
};
use std::{cell::RefCell, sync::Arc};
use wiz_icons::identity;

pub fn window_id(app: &str, package: Option<&std::path::Path>) -> Option<&'static str> {
    match package {
        Some(path) => identity::app(path.to_str()?),
        None => identity::app(app),
    }
}

pub fn entry_id(entry: &Entry) -> Option<&'static str> {
    let path = entry.path.to_string_lossy();
    match entry.kind {
        Kind::App => identity::app(&path).or_else(|| {
            // A packaged app has an unambiguous identity. Its localized title
            // can coincide with an entirely different Windows utility.
            if path
                .get(..6)
                .is_some_and(|p| p.eq_ignore_ascii_case("shell:"))
            {
                None
            } else {
                identity::app(&entry.label)
            }
        }),
        Kind::File => Some(identity::file(&path)),
        Kind::Folder => {
            let named = identity::folder(&entry.label);
            Some(if named == "folder" {
                identity::folder(&path)
            } else {
                named
            })
        }
    }
}

fn pixels(rect: Rect, scale: f32) -> usize {
    (rect.width().min(rect.height()) * scale)
        .round()
        .clamp(1.0, 256.0) as usize
}

fn pixel_rect(center: Pos2, [w, h]: [usize; 2], scale: f32) -> Rect {
    let size = Vec2::new(w as f32, h as f32);
    let origin = center * scale - size * 0.5;
    Rect::from_min_size(
        pos2(origin.x.round(), origin.y.round()) / scale,
        size / scale,
    )
}

fn draw(painter: &Painter, center: Pos2, texture: &TextureHandle) {
    painter.image(
        texture.id(),
        pixel_rect(center, texture.size(), painter.pixels_per_point()),
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

// Keep the common taskbar, Start grid and list sizes warm. Repeated zoom or
// monitor changes cannot grow a per-icon cache without bound.
#[derive(Clone, Default)]
struct Sizes(Vec<(usize, TextureHandle)>);
impl Sizes {
    fn at(&self, edge: usize) -> Option<TextureHandle> {
        self.0
            .iter()
            .find(|(size, _)| *size == edge)
            .map(|(_, t)| t.clone())
    }
    fn insert(&mut self, edge: usize, image: TextureHandle) {
        if self.0.len() >= 5 {
            drop(self.0.remove(0));
        }
        self.0.push((edge, image));
    }
}

pub fn paint_item(
    painter: &Painter,
    rect: Rect,
    enabled: bool,
    identify: impl FnOnce() -> Option<&'static str>,
    native: Option<&NativeIcon>,
) -> bool {
    if enabled
        && let Some(id) = identify()
        && paint(painter, rect, id)
    {
        return true;
    }
    if let Some(texture) = native {
        texture.paint(painter, rect);
        return true;
    }
    enabled && paint(painter, rect, "app")
}

pub fn paint(painter: &Painter, rect: Rect, id: &'static str) -> bool {
    if !painter.is_visible() || !painter.clip_rect().intersects(rect) {
        return true;
    }
    let ctx = painter.ctx();
    let edge = pixels(rect, painter.pixels_per_point());
    let key = Id::new(("sunset", id));
    let found = ctx.data_mut(|d| d.get_temp_mut_or_default::<Sizes>(key).at(edge));
    let texture = if let Some(texture) = found {
        texture
    } else {
        let Some(pixmap) = wiz_icons::render(id, edge as u32) else {
            return false;
        };
        let image = ColorImage::from_rgba_premultiplied([edge, edge], pixmap.data());
        let texture =
            ctx.load_texture(format!("sunset-{id}-{edge}"), image, TextureOptions::LINEAR);
        ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<Sizes>(key)
                .insert(edge, texture.clone())
        });
        texture
    };
    draw(painter, rect.center(), &texture);
    true
}

pub struct NativeIcon {
    source: Arc<ColorImage>,
    sizes: RefCell<Sizes>,
}

impl NativeIcon {
    pub fn new(source: Arc<ColorImage>) -> Self {
        Self {
            source,
            sizes: RefCell::default(),
        }
    }
    pub fn refresh(&mut self, image: &Arc<ColorImage>) {
        if !Arc::ptr_eq(&self.source, image) {
            *self = Self::new(image.clone());
        }
    }
    /// A small bitmap from a shortcut should not obscure the full-size
    /// window icon once the application has started.
    pub fn prefer_pin(&self, running: Option<&Self>) -> bool {
        let edge = |icon: &Self| icon.source.width().min(icon.source.height());
        running.is_none_or(|task| edge(self) >= edge(task))
    }
    fn texture(&self, ctx: &Context, edge: usize) -> TextureHandle {
        if let Some(texture) = self.sizes.borrow().at(edge) {
            return texture;
        }
        let image = resized(self.source.clone(), edge);
        let texture = ctx.load_texture("native-icon", image, TextureOptions::LINEAR);
        self.sizes.borrow_mut().insert(edge, texture.clone());
        texture
    }
    fn paint(&self, painter: &Painter, rect: Rect) {
        if painter.clip_rect().intersects(rect) {
            let texture = self.texture(painter.ctx(), pixels(rect, painter.pixels_per_point()));
            draw(painter, rect.center(), &texture);
        }
    }
}

fn resized(source: Arc<ColorImage>, edge: usize) -> Arc<ColorImage> {
    let longest = source.width().max(source.height());
    if longest == edge || source.size.contains(&0) {
        return source;
    }
    let [w, h] = source
        .size
        .map(|len| ((len * edge + longest / 2) / longest).max(1));
    let raw = source.pixels.iter().flat_map(|p| p.to_array()).collect();
    let Some(raw) = image::RgbaImage::from_raw(source.width() as u32, source.height() as u32, raw)
    else {
        return source;
    };
    // A single bilinear sample aliases fine strokes when a 64- or 256-pixel
    // asset is squeezed into a taskbar slot. Filter all contributing pixels
    // with alpha premultiplied and constrain ringing on transparent edges.
    let mut image = image::imageops::resize(
        &raw,
        w as u32,
        h as u32,
        image::imageops::FilterType::Lanczos3,
    );
    for p in image.pixels_mut() {
        let alpha = p[3];
        for channel in &mut p.0[..3] {
            *channel = (*channel).min(alpha);
        }
    }
    Arc::new(ColorImage::from_rgba_premultiplied([w, h], image.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Opt in locally with open applications. Report only anonymous counts.
    #[test]
    #[ignore = "reads real window icons on the interactive Windows desktop"]
    fn sample_window_icon_sizes() {
        fn sizes(tasks: &[crate::tasks::Task]) -> std::collections::BTreeMap<usize, usize> {
            let mut buckets = std::collections::BTreeMap::new();
            for task in tasks {
                let edge = task.icon.as_ref().map_or(0, |i| i.width().min(i.height()));
                *buckets.entry(edge).or_default() += 1;
            }
            buckets
        }
        let initial = crate::tasks::scan();
        let mut current = initial.clone();
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(200));
            current = crate::tasks::scan();
        }
        println!(
            "Window icon widths, 0 means missing. First {:?}, settled {:?}",
            sizes(&initial),
            sizes(&current)
        );
        assert!(current.iter().any(|t| t.icon.is_some()));
    }

    #[test]
    fn native_and_themed_routes_follow_the_preference() {
        let ctx = Context::default();
        let native = NativeIcon::new(Arc::new(ColorImage::filled([32, 32], Color32::BLUE)));
        let _ = ctx.run_ui(Default::default(), |ui| {
            let rect = Rect::from_min_size(pos2(32., 32.), Vec2::splat(26.));
            let painter = ui.painter();
            assert!(paint_item(
                painter,
                rect,
                true,
                || Some("notepad"),
                Some(&native)
            ));
            assert!(native.sizes.borrow().0.is_empty());
            assert!(paint_item(
                painter,
                rect,
                false,
                || panic!("native mode ran lookup"),
                Some(&native)
            ));
            assert!(native.sizes.borrow().at(26).is_some());
            assert!(paint_item(painter, rect, true, || None, Some(&native)));
            assert!(!paint_item(painter, rect, false, || None, None));
        });
    }
    #[test]
    fn exact_physical_size_at_fractional_zoom() {
        let area = Rect::from_center_size(pos2(30.3, 25.7), Vec2::splat(26.0));
        for (scale, edge) in [
            (1., 26),
            (1.25, 33),
            (1.5, 39),
            (1.75, 46),
            (2., 52),
            (2.5, 65),
        ] {
            assert_eq!(pixels(area, scale), edge);
            let dest = pixel_rect(area.center(), [edge, edge], scale);
            for x in [dest.left(), dest.right(), dest.top(), dest.bottom()] {
                assert!((x * scale - (x * scale).round()).abs() < 0.001);
            }
            assert!((dest.width() * scale - edge as f32).abs() < 0.001);
        }
    }

    #[test]
    fn large_art_replaces_early_bitmap_and_respects_aspect_and_transparency() {
        let ctx = Context::default();
        let initial = Arc::new(ColorImage::filled([16, 16], Color32::RED));
        let mut icon = NativeIcon::new(initial.clone());
        let first = icon.texture(&ctx, 26);
        icon.refresh(&initial);
        assert_eq!(first.id(), icon.texture(&ctx, 26).id());
        let mut large = ColorImage::filled([96, 48], Color32::TRANSPARENT);
        for y in 0..48 {
            for x in 0..48 {
                large[(x, y)] = Color32::WHITE;
            }
        }
        icon.refresh(&Arc::new(large));
        let newer = icon.texture(&ctx, 26);
        let pin = NativeIcon::new(initial);
        assert!(pin.prefer_pin(None));
        assert!(!pin.prefer_pin(Some(&icon)));
        assert!(icon.prefer_pin(Some(&pin)));
        assert_ne!(first.id(), newer.id());
        assert_eq!(newer.size(), [26, 13]);
        let scaled = resized(icon.source.clone(), 27);
        assert!(scaled.pixels.iter().any(|p| (1..255).contains(&p.a())));
        assert!(scaled.pixels.iter().all(|p| p.r() == p.a()));
        for i in 16..=35 {
            let _ = icon.texture(&ctx, i);
        }
        assert!(icon.sizes.borrow().0.len() <= 5);
    }

    #[test]
    fn known_entries_and_unrelated_brands() {
        assert_eq!(
            window_id(
                "ApplicationFrameHost",
                Some(std::path::Path::new(
                    r"shell:AppsFolder\Microsoft.SecHealthUI_8wekyb3d8bbwe!SecHealthUI"
                ))
            ),
            Some("security")
        );
        assert_eq!(
            window_id(
                "Photos",
                Some(std::path::Path::new(r"shell:AppsFolder\ThirdParty_123!App"))
            ),
            None
        );
        assert_eq!(window_id("Notepad", None), Some("notepad"));
        let check = |label: &str, path: &str, kind| {
            entry_id(&Entry {
                label: label.into(),
                path: path.into(),
                kind,
            })
        };
        assert_eq!(
            check("Editor", r"C:\Windows\notepad.exe", Kind::App),
            Some("notepad")
        );
        assert_eq!(
            check("Microsoft Edge", "msedge.exe", Kind::App),
            Some("edge")
        );
        assert_eq!(
            check("Folder", "D:/Downloads", Kind::Folder),
            Some("folder-downloads")
        );
        assert_eq!(check("Report", "Report.PDF", Kind::File), Some("file-pdf"));
        assert_eq!(check("Notepad++", "Notepad++.lnk", Kind::App), None);
        assert_eq!(check("Google Chrome", "chrome.exe", Kind::App), None);
        assert_eq!(
            check("Photos", r"shell:AppsFolder\ThirdParty_123!App", Kind::App),
            None
        );
    }
}
