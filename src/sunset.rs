//! Resolve distinct app identities separately from action icons and Wiz marks.
//! Each cached image is rendered at its destination's physical size.
use crate::catalog::{Entry, Kind};
use eframe::egui::{
    Color32, ColorImage, Context, Id, Painter, Pos2, Rect, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Vec2, pos2,
};
use std::{
    cell::{OnceCell, RefCell},
    sync::Arc,
};
use wiz_icons::identity;

pub fn window_id(
    executable: Option<&std::path::Path>,
    package: Option<&std::path::Path>,
) -> Option<&'static str> {
    package
        .and_then(|path| identity::app(path.to_str()?))
        .or_else(|| identity::app(executable?.to_str()?))
}

pub fn shortcut_id(
    target: Option<&std::path::Path>,
    app_id: Option<&str>,
    arguments: &str,
) -> Option<&'static str> {
    if let Some(app_id) = app_id {
        return identity::app(app_id);
    }
    let id = window_id(target, None)?;
    for arg in arguments
        .split_whitespace()
        .map(|arg| arg.trim_matches('"'))
    {
        let arg = arg.to_ascii_lowercase();
        if id == "explorer" && arg.starts_with(r"shell:appsfolder") {
            return identity::app(&arg);
        }
        let (switch, _) = arg.split_once('=').unwrap_or((&arg, ""));
        if matches!(switch, "--app" | "--app-id") || (id == "steam" && arg.starts_with("steam://"))
        {
            return None;
        }
    }
    Some(id)
}

pub fn entry_id(entry: &Entry) -> Option<&'static str> {
    let path = entry.path.to_string_lossy();
    match entry.kind {
        Kind::App => {
            if entry
                .path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            {
                // App shortcuts are identified by their stored target on the artwork worker.
                return None;
            }
            identity::app(&path)
        }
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
    kind: Kind,
    identify: impl FnOnce() -> Option<&'static str>,
    native: Option<&NativeIcon>,
) -> bool {
    if enabled {
        let id = identify();
        let painted = if kind == Kind::App {
            paint_sunset_app(painter, rect, id, native)
        } else {
            id.is_some_and(|id| paint(painter, rect, id))
        };
        if painted {
            return true;
        }
    }
    if let Some(texture) = native {
        texture.paint(painter, rect);
        return true;
    }
    enabled && paint(painter, rect, "app")
}

pub fn paint_sunset_app(
    painter: &Painter,
    rect: Rect,
    id: Option<&'static str>,
    native: Option<&NativeIcon>,
) -> bool {
    if id.is_some_and(|id| paint(painter, rect, id)) {
        return true;
    }
    if let Some(icon) = native {
        icon.paint_tile(painter, rect);
        return true;
    }
    false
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
    light_tile: OnceCell<bool>,
}

impl NativeIcon {
    pub fn new(source: Arc<ColorImage>) -> Self {
        Self {
            source,
            sizes: RefCell::default(),
            light_tile: OnceCell::new(),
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
    // Retain the tray's native snapshot dimensions when Windows defaults are selected.
    pub fn paint_tray_snapshot(&self, painter: &Painter, rect: Rect) {
        let edge = self.source.width().max(self.source.height());
        let texture = self.texture(painter.ctx(), edge);
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    fn paint_tile(&self, painter: &Painter, rect: Rect) {
        if !painter.is_visible() || !painter.clip_rect().intersects(rect) {
            return;
        }
        let scale = painter.pixels_per_point();
        let edge = pixels(rect, scale);
        let padding = scale.round() as usize;
        let glyph_edge = edge.saturating_sub(2 * padding.max(1)).max(1);
        let tile = pixel_rect(rect.center(), [edge, edge], scale);
        let radius = (tile.width() * 0.22).round();
        let light = *self.light_tile.get_or_init(|| dark_art(&self.source));
        let (fill, edge_light) = if light {
            (
                Color32::from_rgba_unmultiplied(188, 176, 214, 188),
                Color32::from_rgba_unmultiplied(255, 229, 218, 112),
            )
        } else {
            (
                Color32::from_rgba_unmultiplied(53, 47, 72, 218),
                Color32::from_rgba_unmultiplied(231, 173, 163, 90),
            )
        };
        painter.rect_filled(tile, radius, fill);
        painter.rect_stroke(
            tile,
            radius,
            Stroke::new(1.0 / scale, edge_light),
            StrokeKind::Inside,
        );
        let texture = self.texture(painter.ctx(), glyph_edge);
        draw(painter, rect.center(), &texture);
    }

    pub fn paint(&self, painter: &Painter, rect: Rect) {
        if painter.clip_rect().intersects(rect) {
            let texture = self.texture(painter.ctx(), pixels(rect, painter.pixels_per_point()));
            draw(painter, rect.center(), &texture);
        }
    }
}

fn dark_art(source: &ColorImage) -> bool {
    let (mut luma, mut coverage) = (0_u64, 0_u64);
    for pixel in &source.pixels {
        // ColorImage RGB is premultiplied. Transparent pixels carry no weight.
        let [r, g, b, a] = pixel.to_array().map(u64::from);
        luma += 54 * r + 183 * g + 19 * b;
        coverage += a;
    }
    luma * 255 < 90 * 256 * coverage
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

    #[test]
    fn shared_app_icons_resolve_and_draw_at_taskbar_size() {
        use std::path::Path;
        for (exe, id) in [
            (r"C:\Apps\NoteWiz.exe", "notewiz"),
            ("Figma.exe", "figma"),
            ("Postman.exe", "postman"),
            ("ShareX.exe", "sharex"),
        ] {
            assert_eq!(window_id(Some(Path::new(exe)), None), Some(id));
            assert_eq!(shortcut_id(Some(Path::new(exe)), None, ""), Some(id));
            assert!(wiz_icons::render(id, 20).is_some());
        }
        assert_eq!(
            shortcut_id(None, Some("com.batchrouter.NoteWiz"), ""),
            Some("notewiz")
        );
        assert_eq!(
            shortcut_id(
                Some(Path::new("explorer.exe")),
                None,
                r"shell:AppsFolder\com.batchrouter.NoteWiz"
            ),
            Some("notewiz")
        );
        assert_eq!(window_id(Some(Path::new("other-notewiz.exe")), None), None);
    }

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
                Kind::App,
                || Some("notepad"),
                Some(&native)
            ));
            assert!(native.sizes.borrow().0.is_empty());
            assert!(paint_item(
                painter,
                rect,
                false,
                Kind::App,
                || panic!("native mode ran lookup"),
                Some(&native)
            ));
            assert!(native.sizes.borrow().at(26).is_some());
            assert!(paint_item(
                painter,
                rect,
                true,
                Kind::App,
                || None,
                Some(&native)
            ));
            assert!(native.sizes.borrow().at(24).is_some());
            assert!(!paint_item(painter, rect, false, Kind::App, || None, None));
        });
    }
    #[test]
    fn native_tile_adds_contrast_without_recoloring_the_glyph() {
        let ctx = Context::default();
        let color = Color32::from_rgb(12, 72, 35);
        let native = NativeIcon::new(Arc::new(ColorImage::filled([48, 24], color)));
        let area = Rect::from_min_size(pos2(32., 32.), Vec2::splat(26.));
        for (enabled, kind, id, tile) in [
            (false, Kind::App, None, false),
            (true, Kind::Folder, None, false),
            (true, Kind::File, None, false),
            (true, Kind::App, Some("notepad"), false),
            (true, Kind::App, None, true),
        ] {
            let frame = ctx.run_ui(Default::default(), |ui| {
                assert!(paint_item(
                    ui.painter(),
                    area,
                    enabled,
                    kind,
                    || id,
                    Some(&native)
                ));
            });
            let has_tile = frame.shapes.iter().any(|shape| {
                matches!(&shape.shape, eframe::egui::Shape::Rect(rect) if rect.rect == area)
            });
            assert_eq!(has_tile, tile);
        }

        let texture = native.sizes.borrow().at(24).unwrap();
        assert_eq!(texture.size(), [24, 12]);
        assert_eq!(native.light_tile.get(), Some(&true));
        assert!(
            resized(native.source.clone(), 24)
                .pixels
                .iter()
                .all(|&pixel| pixel == color)
        );
    }

    #[test]
    fn shortcut_app_sources_take_priority_over_host_executables() {
        use std::path::Path;
        let edge = Some(Path::new("msedge.exe"));
        let steam = Some(Path::new("steam.exe"));
        let explorer = Some(Path::new("explorer.exe"));
        assert_eq!(shortcut_id(edge, None, ""), Some("edge"));
        assert_eq!(shortcut_id(edge, None, "--app-id=123"), None);
        assert_eq!(shortcut_id(edge, Some("Contoso.WebApp"), ""), None);
        assert_eq!(shortcut_id(steam, None, "-silent"), Some("steam"));
        assert_eq!(
            shortcut_id(steam, None, r#""steam://rungameid/1234""#),
            None
        );
        assert_eq!(
            shortcut_id(
                explorer,
                None,
                r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!App"
            ),
            Some("chatgpt")
        );
        assert_eq!(
            shortcut_id(edge, Some("OpenAI.Codex_2p2nqsd0c76g0!App"), ""),
            Some("chatgpt")
        );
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
    fn chatgpt_and_steam_resolve_from_app_sources_without_window_titles() {
        use std::path::Path;
        let chatgpt = Path::new(r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!App");
        let steam = Path::new(r"C:\Program Files (x86)\Steam\steam.exe");
        assert_eq!(window_id(None, Some(chatgpt)), Some("chatgpt"));
        assert_eq!(window_id(Some(steam), None), Some("steam"));
        assert_eq!(
            window_id(Some(Path::new("SteamWebHelper.exe")), None),
            Some("steam")
        );
        let entry = |label: &str, path: &Path| Entry {
            label: label.into(),
            path: path.into(),
            kind: Kind::App,
        };
        assert_eq!(entry_id(&entry("AI client", chatgpt)), Some("chatgpt"));
        assert_eq!(entry_id(&entry("Game client", steam)), Some("steam"));
        assert_eq!(
            entry_id(&entry("ChatGPT", Path::new("unrelated.exe"))),
            None
        );
        assert_eq!(
            entry_id(&entry("Steam", Path::new("steam://rungameid/1234"))),
            None
        );
    }

    #[test]
    fn known_entries_and_unrelated_brands() {
        assert_eq!(
            window_id(
                Some(std::path::Path::new("ApplicationFrameHost.exe")),
                Some(std::path::Path::new(
                    r"shell:AppsFolder\Microsoft.SecHealthUI_8wekyb3d8bbwe!SecHealthUI"
                ))
            ),
            Some("security")
        );
        assert_eq!(
            window_id(
                Some(std::path::Path::new("ApplicationFrameHost.exe")),
                Some(std::path::Path::new(r"shell:AppsFolder\ThirdParty_123!App"))
            ),
            None
        );
        assert_eq!(
            window_id(Some(std::path::Path::new("notepad.exe")), None),
            Some("notepad")
        );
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
        assert_eq!(
            check("Google Chrome", "chrome.exe", Kind::App),
            Some("chrome")
        );
        assert_eq!(check("New Browser", "my-chrome.exe", Kind::App), None);
        assert_eq!(
            check("Photos", r"shell:AppsFolder\ThirdParty_123!App", Kind::App),
            None
        );
    }
}
