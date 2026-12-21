use egui::{Context, FontData, FontDefinitions, FontFamily};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use tracing::{info, warn};

pub const FONT_REGULAR: &str = "SegoeRegular";
pub const FONT_LIGHT: &str = "SegoeLight";
pub const FONT_SEMIBOLD: &str = "SegoeSemibold";
pub const FONT_BOLD: &str = "SegoeBold";
pub const FONT_ICONS: &str = "SegoeIcons";
pub const FONT_MONO: &str = "CascadiaOrConsolas";
pub const FONT_CJK_FALLBACK: &str = "MicrosoftYaHeiFallback";

const PATH_SEGOE_REGULAR: &str = r"C:\Windows\Fonts\segoeui.ttf";
const PATH_SEGOE_LIGHT: &str = r"C:\Windows\Fonts\segoeuil.ttf";
const PATH_SEGOE_SEMIBOLD: &str = r"C:\Windows\Fonts\seguisb.ttf";
const PATH_SEGOE_BOLD: &str = r"C:\Windows\Fonts\segoeuib.ttf";
const PATH_SEGOE_ICONS: &str = r"C:\Windows\Fonts\SegoeIcons.ttf";
const PATH_MONO_CONSOLAS: &str = r"C:\Windows\Fonts\consola.ttf";
const PATH_CJK_MSYH: &str = r"C:\Windows\Fonts\msyh.ttc";
const PATH_CJK_MALGUN: &str = r"C:\Windows\Fonts\malgun.ttf";

pub struct FontManager {
    base_defs: FontDefinitions,
    cjk_loaded: bool,
}

impl Default for FontManager {
    fn default() -> Self {
        Self::new()
    }
}

impl FontManager {
    pub fn new() -> Self {
        let mut font_data: BTreeMap<String, Arc<FontData>> = BTreeMap::new();
        let mut families: BTreeMap<FontFamily, Vec<String>> = BTreeMap::new();

        let load_font = |path: &str| -> Option<Arc<FontData>> {
            let p = Path::new(path);
            match std::fs::read(p) {
                Ok(bytes) => Some(Arc::new(FontData::from_owned(bytes))),
                Err(err) => {
                    warn!("Could not load system font {path}: {err}");
                    None
                }
            }
        };

        if let Some(d) = load_font(PATH_SEGOE_REGULAR) {
            font_data.insert(FONT_REGULAR.to_string(), d);
        }
        if let Some(d) = load_font(PATH_SEGOE_LIGHT) {
            font_data.insert(FONT_LIGHT.to_string(), d);
        }
        if let Some(d) = load_font(PATH_SEGOE_SEMIBOLD) {
            font_data.insert(FONT_SEMIBOLD.to_string(), d);
        }
        if let Some(d) = load_font(PATH_SEGOE_BOLD) {
            font_data.insert(FONT_BOLD.to_string(), d);
        }
        if let Some(d) = load_font(PATH_SEGOE_ICONS) {
            font_data.insert(FONT_ICONS.to_string(), d);
        }
        if let Some(d) = load_font(PATH_MONO_CONSOLAS) {
            font_data.insert(FONT_MONO.to_string(), d);
        }

        let mut proportional = Vec::new();
        if font_data.contains_key(FONT_REGULAR) {
            proportional.push(FONT_REGULAR.to_string());
        }
        if font_data.contains_key(FONT_SEMIBOLD) {
            proportional.push(FONT_SEMIBOLD.to_string());
        }
        if font_data.contains_key(FONT_ICONS) {
            proportional.push(FONT_ICONS.to_string());
        }
        families.insert(FontFamily::Proportional, proportional);

        let mut mono = Vec::new();
        if font_data.contains_key(FONT_MONO) {
            mono.push(FONT_MONO.to_string());
        }
        if font_data.contains_key(FONT_REGULAR) {
            mono.push(FONT_REGULAR.to_string());
        }
        families.insert(FontFamily::Monospace, mono);

        // Explicit static weight families so epaint/ab_glyph renders true Light/Semibold/Bold weights
        if font_data.contains_key(FONT_LIGHT) {
            families.insert(
                FontFamily::Name(FONT_LIGHT.into()),
                vec![FONT_LIGHT.to_string(), FONT_REGULAR.to_string()],
            );
        }
        if font_data.contains_key(FONT_REGULAR) {
            families.insert(
                FontFamily::Name(FONT_REGULAR.into()),
                vec![FONT_REGULAR.to_string()],
            );
        }
        if font_data.contains_key(FONT_SEMIBOLD) {
            families.insert(
                FontFamily::Name(FONT_SEMIBOLD.into()),
                vec![FONT_SEMIBOLD.to_string(), FONT_REGULAR.to_string()],
            );
        }
        if font_data.contains_key(FONT_BOLD) {
            families.insert(
                FontFamily::Name(FONT_BOLD.into()),
                vec![FONT_BOLD.to_string(), FONT_SEMIBOLD.to_string(), FONT_REGULAR.to_string()],
            );
        }
        if font_data.contains_key(FONT_ICONS) {
            families.insert(
                FontFamily::Name(FONT_ICONS.into()),
                vec![FONT_ICONS.to_string()],
            );
        }

        let base_defs = FontDefinitions {
            font_data,
            families,
        };

        Self {
            base_defs,
            cjk_loaded: false,
        }
    }

    pub fn install(&self, ctx: &Context) {
        ctx.set_fonts(self.base_defs.clone());
    }

    /// Creates an independent FontManager sharing the base `Arc<FontData>` weights so a secondary
    /// viewport `egui::Context` (such as Mini-Player) can install fonts and manage its own lazy CJK
    /// fallback without duplicating raw `.ttf` allocations.
    pub fn clone_base(&self) -> Self {
        Self {
            base_defs: self.base_defs.clone(),
            cjk_loaded: self.cjk_loaded,
        }
    }

    /// Checks whether a string contains CJK / Hangul / Kana / supplementary glyphs not covered by
    /// `segoeui*.ttf`, and lazily registers Microsoft YaHei / Malgun Gothic only if needed.
    /// Latin Extended (including Vietnamese such as `Đánh Đổi`) is natively covered by `segoeui*.ttf`.
    pub fn ensure_glyphs_for_text(&mut self, ctx: &Context, text: &str) {
        if self.cjk_loaded || text.is_ascii() {
            return;
        }
        if !text.chars().any(needs_cjk_fallback) {
            return;
        }

        self.cjk_loaded = true;
        let path = if Path::new(PATH_CJK_MSYH).exists() {
            PATH_CJK_MSYH
        } else if Path::new(PATH_CJK_MALGUN).exists() {
            PATH_CJK_MALGUN
        } else {
            return;
        };

        match std::fs::read(path) {
            Ok(bytes) => {
                info!("Lazily loading CJK fallback font from {path}");
                self.base_defs
                    .font_data
                    .insert(FONT_CJK_FALLBACK.to_string(), Arc::new(FontData::from_owned(bytes)));
                for fam_name in [
                    FontFamily::Proportional,
                    FontFamily::Name(FONT_LIGHT.into()),
                    FontFamily::Name(FONT_REGULAR.into()),
                    FontFamily::Name(FONT_SEMIBOLD.into()),
                    FontFamily::Name(FONT_BOLD.into()),
                ] {
                    if let Some(list) = self.base_defs.families.get_mut(&fam_name) {
                        if !list.iter().any(|n| n == FONT_CJK_FALLBACK) {
                            list.push(FONT_CJK_FALLBACK.to_string());
                        }
                    }
                }
                ctx.set_fonts(self.base_defs.clone());
            }
            Err(err) => {
                warn!("Failed to read lazy CJK fallback font {path}: {err}");
            }
        }
    }
}

pub fn needs_cjk_fallback(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x3000..=0x30FF // CJK Symbols, Hiragana, Katakana
        | 0x3130..=0x318F // Hangul Compatibility Jamo
        | 0x3400..=0x4DBF // CJK Extension A
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0xAC00..=0xD7AF // Hangul Syllables
        | 0xF900..=0xFAFF // CJK Compatibility Ideographs
        | 0xFF00..=0xFFEF // Halfwidth/Fullwidth CJK forms
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_latin_extended_does_not_trigger_cjk_fallback() {
        for ch in "Đánh Đổi — Obito & RPT MCK (Việt Nam ệ ư ơ)".chars() {
            assert!(
                !needs_cjk_fallback(ch),
                "Vietnamese char '{ch}' must be served natively by segoeui.ttf without loading 19MB CJK font"
            );
        }
        assert!(needs_cjk_fallback('日'));
        assert!(needs_cjk_fallback('한'));
        assert!(needs_cjk_fallback('あ'));
    }
}
