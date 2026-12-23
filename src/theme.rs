// SPDX-License-Identifier: GPL-3.0-only
//! Ctrl Tonal, the series' look (CtrlTheme.kt, Tonal.kt, Pulse.kt, Island.kt): every screen is built
//! from deep tones of one colour family (soft light ones in light mode), with cards as solid rounded
//! blocks one tone above the background and a see-through floating tab bar in the bar tone.
//!
//! The tones are worked out from one colour, as on Android: the system accent (libadwaita's, set in
//! the phone's settings) when "Colour from wallpaper" is on and the desktop offers one, otherwise
//! SeerrCtrl's own sky blue. Light or dark: System (Phosh's setting through libadwaita's
//! StyleManager), Light, Dark or Black. The palette is written as CSS variables and swapped whenever
//! any of that changes.

use std::cell::{Cell, RefCell};


/// SeerrCtrl's own colour, the seed of every tone when wallpaper colours are off (CtrlColors.TonalSeed).
const SEED: Rgb = Rgb(0x38 as f32 / 255.0, 0xBD as f32 / 255.0, 0xF8 as f32 / 255.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub f32, pub f32, pub f32);

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

impl Rgb {
    fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", byte(self.0), byte(self.1), byte(self.2))
    }
    fn rgba(self, a: f32) -> String {
        format!("rgba({}, {}, {}, {a})", byte(self.0), byte(self.1), byte(self.2))
    }
}

fn rgb(hex: u32) -> Rgb {
    Rgb(((hex >> 16) & 0xFF) as f32 / 255.0, ((hex >> 8) & 0xFF) as f32 / 255.0, (hex & 0xFF) as f32 / 255.0)
}

fn hue(c: Rgb) -> f32 {
    let Rgb(r, g, b) = c;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d == 0.0 {
        return 0.0;
    }
    let h = if max == r {
        ((g - b) / d) % 6.0
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    if h < 0.0 { h + 360.0 } else { h }
}

fn hsl(hue: f32, s: f32, l: f32) -> Rgb {
    let h = ((hue % 360.0) + 360.0) % 360.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgb(r + m, g + m, b + m)
}

/// Ctrl Tonal's tones (Tonal.kt): dark mode is deep and close to black: [background] is the darkest
/// tone, cards sit one step up on [surface], small things (icon tiles, chips) one more on [raised],
/// and floating bars on [highest].
#[derive(Clone, Copy, Debug)]
pub struct Tonal {
    pub background: Rgb,
    pub surface: Rgb,
    pub raised: Rgb,
    pub highest: Rgb,
    pub primary: Rgb,
    pub on_primary: Rgb,
    pub primary_container: Rgb,
    pub on_primary_container: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
}

impl Tonal {
    /// Worked out from one colour: hue kept, tones set per role (Tonal.fromSeed).
    pub fn from_seed(seed: Rgb, dark: bool) -> Tonal {
        let h = hue(seed);
        if dark {
            Tonal {
                background: hsl(h, 0.18, 0.055),
                surface: hsl(h, 0.13, 0.11),
                raised: hsl(h, 0.12, 0.145),
                highest: hsl(h, 0.11, 0.19),
                primary: hsl(h, 0.75, 0.80),
                on_primary: hsl(h, 0.55, 0.18),
                primary_container: hsl(h, 0.42, 0.27),
                on_primary_container: hsl(h, 0.80, 0.90),
                text: hsl(h, 0.12, 0.92),
                muted: hsl(h, 0.10, 0.72),
            }
        } else {
            Tonal {
                background: hsl(h, 0.30, 0.975),
                surface: hsl(h, 0.25, 0.935),
                raised: hsl(h, 0.22, 0.905),
                highest: hsl(h, 0.20, 0.88),
                primary: hsl(h, 0.60, 0.33),
                on_primary: Rgb(1.0, 1.0, 1.0),
                primary_container: hsl(h, 0.60, 0.86),
                on_primary_container: hsl(h, 0.60, 0.15),
                text: hsl(h, 0.15, 0.10),
                muted: hsl(h, 0.10, 0.35),
            }
        }
    }
}

fn luminance(c: Rgb) -> f32 {
    let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
}

/// WCAG's contrast between two colours, 1 to 21.
fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The colours of the status words (CtrlStatus): available, partial, processing, pending, declined, 4K
/// and open. In light mode the bright ones can't be read, so each has a darker tone there; "open" is
/// the accent, whose hue is the wallpaper's: darkened as far as it needs.
fn status_colours(t: &Tonal, dark: bool) -> [Rgb; 7] {
    if dark {
        return [rgb(0x34D399), rgb(0xA3E635), rgb(0x60A5FA), rgb(0xFBBF24), rgb(0xFB7185), rgb(0xF472B6), t.primary];
    }
    let mut open = t.primary;
    while contrast(open, t.raised) < 4.6 {
        open = Rgb(open.0 * 0.95, open.1 * 0.95, open.2 * 0.95);
    }
    [rgb(0x065F46), rgb(0x3F6212), rgb(0x1D4ED8), rgb(0x92400E), rgb(0xBE1F3E), rgb(0xBE185D), open]
}

thread_local! {
    /// ("Colour from wallpaper", "Reduce transparency"), as on Android.
    static OPTIONS: Cell<(bool, bool)> = const { Cell::new((true, false)) };
    static CHOICE: RefCell<String> = const { RefCell::new(String::new()) };
    static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

/// The seed: the system accent when "Colour from wallpaper" is on and the desktop has one.
fn seed() -> (Rgb, bool) {
    let sm = adw::StyleManager::default();
    let (wallpaper, _) = OPTIONS.with(|o| o.get());
    if wallpaper && sm.is_system_supports_accent_colors() {
        let c = sm.accent_color_rgba();
        return (Rgb(c.red(), c.green(), c.blue()), true);
    }
    (SEED, false)
}

/// The CSS variables of the current look.
fn css(dark: bool, black: bool) -> String {
    let (seed, from_system) = seed();
    let (_, reduce) = OPTIONS.with(|o| o.get());
    let t = Tonal::from_seed(seed, dark);
    // The fill accent: SeerrCtrl's sky blue, or the wallpaper's (Material You's dark primary, tone 80).
    let accent = if from_system { Tonal::from_seed(seed, true).primary } else { SEED };
    let bg = if black && dark { Rgb(0.0, 0.0, 0.0) } else { t.background };
    // Laid under the page inside the floating bar's blur, as Haze does with the background colour.
    crate::ui::blurbar::set_backdrop(bg.0, bg.1, bg.2);
    // The fixed parts of the Ctrl palette (CtrlColors.BaseDark / BaseLight).
    let (border, inactive, error, on_error, knob_off, warning) = if dark {
        (rgb(0x1F2025), rgb(0x7A7E87), rgb(0xFB7185), rgb(0x000000), rgb(0x7A7E87), rgb(0xFBBF24))
    } else {
        (rgb(0xD9DCE2), rgb(0x747882), rgb(0xD12B4A), rgb(0xFFFFFF), rgb(0x747882), rgb(0xB45309))
    };
    // The floating tab bar: the highest tone, see-through (42%), or solid with "Reduce transparency".
    let bar = if reduce { t.highest.hex() } else { t.highest.rgba(0.42) };
    let edge = if dark { "rgba(255, 255, 255, 0.07)" } else { "rgba(255, 255, 255, 0.6)" };
    let [available, partial, processing, pending, declined, four_k, open] = status_colours(&t, dark).map(Rgb::hex);
    let css = format!(
        ":root {{
  --st-available: {available};
  --st-partial: {partial};
  --st-processing: {processing};
  --st-pending: {pending};
  --st-declined: {declined};
  --st-4k: {four_k};
  --st-open: {open};
  --accent-bg-color: {accent};
  --accent-fg-color: #000000;
  --accent-color: {primary};
  --window-bg-color: {bg};
  --window-fg-color: {text};
  --view-bg-color: {bg};
  --view-fg-color: {text};
  --headerbar-bg-color: {bg};
  --headerbar-fg-color: {text};
  --headerbar-backdrop-color: {bg};
  --headerbar-shade-color: transparent;
  --headerbar-border-color: transparent;
  --card-bg-color: {surface};
  --card-fg-color: {text};
  --popover-bg-color: {surface};
  --popover-fg-color: {text};
  --dialog-bg-color: {surface};
  --dialog-fg-color: {text};
  --sidebar-bg-color: {bg};
  --thumbnail-bg-color: {surface};
  --destructive-bg-color: {error};
  --destructive-fg-color: {on_error};
  --destructive-color: {error};
  --error-bg-color: {error};
  --error-fg-color: {on_error};
  --error-color: {error};
  --ctrl-surface: {surface};
  --ctrl-raised: {raised};
  --ctrl-highest: {highest};
  --ctrl-divider: {raised};
  --ctrl-border: {border};
  --ctrl-muted: {muted};
  --ctrl-inactive: {inactive};
  --ctrl-strong: {primary};
  --ctrl-on-strong: {on_primary};
  --ctrl-tab-fill: {container};
  --ctrl-tab-ink: {on_container};
  --ctrl-bar: {bar};
  --ctrl-bar-edge: {edge};
  --ctrl-switch-off: {highest};
  --ctrl-knob-off: {knob_off};
  --ctrl-track: {raised};
  --ctrl-pin-empty: {highest};
  --ctrl-warning: {warning};
  --ctrl-chip: {chip};
  --ctrl-chip-border: {highest};
  --ctrl-error-container: {error_container};
}}
",
        accent = accent.hex(),
        primary = t.primary.hex(),
        bg = bg.hex(),
        text = t.text.hex(),
        surface = t.surface.hex(),
        raised = t.raised.hex(),
        highest = t.highest.hex(),
        muted = t.muted.hex(),
        on_primary = t.on_primary.hex(),
        container = t.primary_container.hex(),
        on_container = t.on_primary_container.hex(),
        border = border.hex(),
        inactive = inactive.hex(),
        error = error.hex(),
        on_error = on_error.hex(),
        knob_off = knob_off.hex(),
        warning = warning.hex(),
        chip = accent.rgba(if dark { 0.12 } else { 0.18 }),
        error_container = error.rgba(0.16),
    );
    css
}

fn load_palette() {
    let Some(display) = gtk::gdk::Display::default() else { return };
    let dark = adw::StyleManager::default().is_dark();
    let black = CHOICE.with(|c| c.borrow().as_str() == "black");
    let text = css(dark, black);
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&text);
    PROVIDER.with(|p| {
        if let Some(old) = p.borrow_mut().take() {
            gtk::style_context_remove_provider_for_display(&display, &old);
        }
        // Above libadwaita's own colours, below the app's rules.
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION - 1);
        p.replace(Some(provider));
    });
}

/// Call once at startup with the GResource prefix holding the CSS rules.
pub fn init(resource_prefix: &str, choice: &str, wallpaper: bool, reduce_transparency: bool) {
    OPTIONS.with(|o| o.set((wallpaper, reduce_transparency)));
    crate::ui::blurbar::set_enabled(!reduce_transparency);
    let sm = adw::StyleManager::default();
    sm.connect_dark_notify(|_| load_palette());
    // The phone's accent colour changed in its settings.
    sm.connect_accent_color_notify(|_| load_palette());
    if let Some(display) = gtk::gdk::Display::default() {
        for file in ["style.css"] {
            if gtk::gio::resources_lookup_data(&format!("{resource_prefix}/{file}"), gtk::gio::ResourceLookupFlags::NONE).is_err() {
                continue;
            }
            let rules = gtk::CssProvider::new();
            rules.load_from_resource(&format!("{resource_prefix}/{file}"));
            gtk::style_context_add_provider_for_display(&display, &rules, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
    }
    apply(choice);
}

pub fn apply(choice: &str) {
    CHOICE.with(|c| c.replace(choice.to_string()));
    let sm = adw::StyleManager::default();
    sm.set_color_scheme(match choice {
        "light" => adw::ColorScheme::ForceLight,
        "dark" | "black" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    });
    load_palette();
}

/// "Colour from wallpaper" and "Reduce transparency" (as on Android).
pub fn set_options(wallpaper: bool, reduce_transparency: bool) {
    OPTIONS.with(|o| o.set((wallpaper, reduce_transparency)));
    crate::ui::blurbar::set_enabled(!reduce_transparency);
    load_palette();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_blue_tones_match_android() {
        let d = Tonal::from_seed(SEED, true);
        assert_eq!(d.background.hex(), "#0C0F11");
        assert_eq!(d.surface.hex(), "#181D20");
        assert_eq!(d.primary.hex(), "#A6DBF2");
        assert_eq!(d.primary_container.hex(), "#285062");
        let l = Tonal::from_seed(SEED, false);
        assert_eq!(l.background.hex(), "#F7F9FB");
        assert_eq!(l.primary.hex(), "#226887");
        assert_eq!(l.highest.hex(), "#DAE3E7");
    }

    #[test]
    fn status_words_can_be_read() {
        for h in (0..360).step_by(5) {
            for dark in [true, false] {
                let t = Tonal::from_seed(hsl(h as f32, 0.8, 0.5), dark);
                for c in status_colours(&t, dark).into_iter().chain([t.muted]) {
                    for bg in [t.background, t.surface, t.raised] {
                        assert!(contrast(c, bg) >= 4.5, "{} on {} (hue {h}, dark {dark}): {}", c.hex(), bg.hex(), contrast(c, bg));
                    }
                    // The detail page (.on-backdrop): half the tone and half text, on the darkest or lightest picture.
                    let mix = |a: Rgb, b: Rgb, k: f32| Rgb(a.0 * k + b.0 * (1.0 - k), a.1 * k + b.1 * (1.0 - k), a.2 * k + b.2 * (1.0 - k));
                    let picture = if dark { Rgb(1.0, 1.0, 1.0) } else { Rgb(0.0, 0.0, 0.0) };
                    let (c, bg) = (mix(c, t.text, 0.5), mix(t.background, picture, 0.74));
                    assert!(contrast(c, bg) >= 4.5, "{} on a picture {} (hue {h}, dark {dark}): {}", c.hex(), bg.hex(), contrast(c, bg));
                }
            }
        }
    }
}
