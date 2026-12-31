//! Colors, sizes and fonts of everything the user reads or clicks. Sizes are
//! points; [`set_scale`] enlarges them as the monitor does with other programs.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use egui::epaint::text::{FallbackRequest, FontInsert, FontPriority, InsertFontFamily};
use egui::{Color32, Context, CornerRadius, FontData, FontFamily, FontId, Stroke, vec2};
use nudgeling_protocol::UiLanguage;

/// Panel of the menu; nearly opaque, any desktop may lie behind.
pub const BACK: Color32 = Color32::from_rgba_premultiplied(26, 24, 35, 247);
/// Rows and buttons.
pub const CARD: Color32 = Color32::from_rgb(0x2a, 0x27, 0x37);
/// Below the pointer.
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x36, 0x32, 0x47);
/// Held down.
pub const CARD_PRESSED: Color32 = Color32::from_rgb(0x47, 0x41, 0x60);
/// Buttons on a card, below the pointer.
pub const INNER_HOVER: Color32 = Color32::from_rgb(0x56, 0x50, 0x70);
/// Outline of the panel.
pub const EDGE: Color32 = Color32::from_rgba_premultiplied(0x1c, 0x1c, 0x1c, 0x1c);
/// Text.
pub const TEXT: Color32 = Color32::from_rgb(0xf4, 0xf2, 0xfb);
/// Explanations.
pub const DIM: Color32 = Color32::from_rgb(0xab, 0xa6, 0xc0);
/// What is chosen or switched on.
pub const ACCENT: Color32 = Color32::from_rgb(0x8b, 0x7b, 0xff);
/// The same below the pointer.
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xa0, 0x93, 0xff);
/// The area of the settings that is open, as a chosen slice of the wheel.
pub const AREA: Color32 = Color32::from_rgb(0x5a, 0x46, 0xd6);
/// Buttons that stand out, below the pointer. White is readable on both.
pub const AREA_HOVER: Color32 = Color32::from_rgb(0x6c, 0x5a, 0xe0);
/// Behind the areas.
pub const SIDE: Color32 = Color32::from_rgb(0x22, 0x1e, 0x33);
/// Friendship.
pub const HEART: Color32 = Color32::from_rgb(0xff, 0x8d, 0xb4);
/// State: fine.
pub const GOOD: Color32 = Color32::from_rgb(0x67, 0xd9, 0x9a);
/// State: wait.
pub const WAITING: Color32 = Color32::from_rgb(0xff, 0xc8, 0x61);
/// State: broken, and buttons that ask back.
pub const BAD: Color32 = Color32::from_rgb(0xff, 0x7d, 0x7d);
/// The speech bubble.
pub const PAPER: Color32 = Color32::from_rgba_premultiplied(245, 245, 245, 245);
/// Text in the speech bubble.
pub const INK: Color32 = Color32::from_rgb(0x26, 0x23, 0x3a);

/// Size of normal text.
pub const TEXT_PX: f32 = 14.0;
/// Size of explanations.
pub const SMALL_PX: f32 = 12.0;
/// Size of the title.
pub const TITLE_PX: f32 = 17.0;
/// Corners of buttons.
pub const RADIUS: CornerRadius = CornerRadius::same(9);

const STRONG: &str = "strong";
const HAND: &str = "hand";

/// Handwriting, where the system has some.
pub fn hand(ctx: &Context) -> FontFamily {
    let hand = FontFamily::Name(HAND.into());
    let known = ctx.fonts_mut(|fonts| fonts.definitions().families.contains_key(&hand));
    if known {
        hand
    } else {
        FontFamily::Proportional
    }
}

/// Font of the title: semibold where the system has one.
pub fn title_font(ctx: &Context) -> FontId {
    let strong = FontFamily::Name(STRONG.into());
    let known = ctx.fonts_mut(|fonts| fonts.definitions().families.contains_key(&strong));
    let family = if known {
        strong
    } else {
        FontFamily::Proportional
    };
    FontId::new(TITLE_PX, family)
}

/// Monitor scale in steps of 5 %, between 100 and 300 %.
#[must_use]
pub fn snap_scale(scale: f32) -> f32 {
    ((scale / 0.05).round() * 0.05).clamp(1.0, 3.0)
}

/// Draws everything `scale` times as large (1.0 = 100 %).
pub fn set_scale(ctx: &Context, scale: f32) {
    ctx.set_pixels_per_point(snap_scale(scale));
}

/// The menus are in `language`: Chinese ones want their own font first.
pub fn set_language(ctx: &Context, language: UiLanguage) {
    let is_chinese = language == UiLanguage::Zh;
    let id = egui::Id::unique("nudgeling-chinese");
    let wants = ctx.data_mut(|data| data.get_temp_mut_or_default::<Arc<AtomicBool>>(id).clone());
    if wants.swap(is_chinese, Ordering::Relaxed) != is_chinese {
        // Without those that were loaded for the language before.
        ctx.set_fonts(definitions());
    }
}

/// Sets look and fonts. Call once before the first frame; more calls do
/// nothing to the fonts.
pub fn apply(ctx: &Context) {
    let done = egui::Id::unique("nudgeling-fonts");
    if !ctx.data(|data| data.get_temp::<bool>(done).unwrap_or(false)) {
        ctx.data_mut(|data| data.insert_temp(done, true));
        install_fonts(ctx);
    }
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = vec2(6.0, 6.0);
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        style.spacing.scroll.bar_width = 5.0;
        for (name, size) in [
            (egui::TextStyle::Body, TEXT_PX),
            (egui::TextStyle::Button, TEXT_PX),
            (egui::TextStyle::Small, SMALL_PX),
            (egui::TextStyle::Heading, TITLE_PX),
        ] {
            style.text_styles.insert(name, FontId::proportional(size));
        }
        let visuals = &mut style.visuals;
        visuals.override_text_color = Some(TEXT);
        visuals.weak_text_color = Some(DIM);
        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.5);
        visuals.selection.stroke = Stroke::new(1.0, TEXT);
        visuals.text_cursor.stroke = Stroke::new(1.5, TEXT);
        for (widget, fill) in [
            (&mut visuals.widgets.inactive, CARD),
            (&mut visuals.widgets.hovered, CARD_HOVER),
            (&mut visuals.widgets.active, CARD_PRESSED),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.corner_radius = RADIUS;
            widget.fg_stroke = Stroke::new(1.0, TEXT);
        }
    });
}

/// Fonts of the system, the first that exists of each list. The built-in
/// ones of egui stay as fallback, so missing files are no error.
const REGULAR: &[&str] = &[
    "C:/Windows/Fonts/segoeui.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    // Android
    "/system/fonts/Roboto-Regular.ttf",
];
const SEMIBOLD: &[&str] = &[
    "C:/Windows/Fonts/seguisb.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
];
const HANDWRITING: &[&str] = &["C:/Windows/Fonts/segoepr.ttf"];
/// Those that draw simplified Chinese as it is written in China. Behind the
/// Japanese font a sentence would come out of two fonts, letter by letter.
const CHINESE: &[&str] = &["C:/Windows/Fonts/msyh.ttc"];
/// Chinese, Japanese and Korean, loaded only when such a letter appears.
const ASIAN: &[&str] = &[
    "C:/Windows/Fonts/YuGothM.ttc",
    "C:/Windows/Fonts/msyh.ttc",
    "C:/Windows/Fonts/meiryo.ttc",
    "C:/Windows/Fonts/malgun.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    // Android
    "/system/fonts/NotoSansCJK-Regular.ttc",
];

fn read(path: &str) -> Option<FontData> {
    std::fs::read(Path::new(path))
        .ok()
        .map(FontData::from_owned)
}

fn definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some(data) = REGULAR.iter().find_map(|path| read(path)) {
        fonts.font_data.insert("system".to_owned(), Arc::new(data));
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "system".to_owned());
        }
    }
    if let Some(data) = HANDWRITING.iter().find_map(|path| read(path)) {
        fonts.font_data.insert(HAND.to_owned(), Arc::new(data));
        let mut family = vec![HAND.to_owned()];
        family.extend(fallback.clone());
        (fonts.families).insert(FontFamily::Name(HAND.into()), family);
    }
    if let Some(data) = SEMIBOLD.iter().find_map(|path| read(path)) {
        fonts.font_data.insert(STRONG.to_owned(), Arc::new(data));
        let mut family = vec![STRONG.to_owned()];
        family.extend(fallback);
        fonts
            .families
            .insert(FontFamily::Name(STRONG.into()), family);
    }
    fonts
}

fn install_fonts(ctx: &Context) {
    ctx.set_fonts(definitions());
    let id = egui::Id::unique("nudgeling-chinese");
    let is_chinese =
        ctx.data_mut(|data| data.get_temp_mut_or_default::<Arc<AtomicBool>>(id).clone());
    let first = CHINESE.iter().map(|path| (path, true));
    for (path, only_chinese) in first.chain(ASIAN.iter().map(|path| (path, false))) {
        let is_chinese = Arc::clone(&is_chinese);
        let loaded: OnceLock<Option<FontData>> = OnceLock::new();
        ctx.add_font_provider(Arc::new(move |request: &FallbackRequest<'_>| {
            let first = request.cluster.chars().next()?;
            if first < '\u{1100}'
                || (only_chinese && !is_chinese.load(Ordering::Relaxed))
                || !Path::new(path).exists()
            {
                return None;
            }
            let data = loaded.get_or_init(|| read(path)).clone()?;
            let family = InsertFontFamily {
                family: request.family.clone(),
                priority: FontPriority::Lowest,
            };
            Some(FontInsert::new(path, data, vec![family]))
        }));
    }
}
