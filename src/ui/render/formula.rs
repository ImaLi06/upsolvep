//! Display formulas (`$$...$$`) as images typeset by RaTeX, on terminals
//! that show images (Kitty, iTerm2, Sixel). Elsewhere, and for a formula
//! that cannot be typeset, the Unicode text stays (see `markdown`).
//!
//! The terminal is asked once at startup (`init`) what it can show and how
//! big a cell is in pixels. Each formula is made into an image once and
//! kept; a frame only places it. On Kitty the image travels inside the
//! cells (Unicode placeholders), so scrolling and popups over it need
//! nothing special.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use image::DynamicImage;
use ratatui::Frame;
use ratatui::layout::{Rect, Size};
use ratatui_image::picker::cap_parser::QueryStdioOptions;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::Protocol;
use ratatui_image::{Image, Resize};

/// How long to wait for the terminal's answer at startup. Terminals that
/// answer do so at once; one that never does only delays startup this much.
const QUERY_TIMEOUT: Duration = Duration::from_millis(500);

/// Formulas kept at most; past this the cache starts over.
const MAX_KEPT: usize = 256;

/// Pixels RaTeX leaves on each side of a formula image, so glyphs at the
/// edge are not cut.
const IMAGE_PADDING: f32 = 2.0;

/// The colour of the glyphs: `theme::CODE` (xterm 180, #d7af87), the colour
/// of formulas in Unicode, so a formula looks the same either way.
const COLOR: (f32, f32, f32) = (
    0xd7 as f32 / 255.0,
    0xaf as f32 / 255.0,
    0x87 as f32 / 255.0,
);

thread_local! {
    /// `None`: images are off (not asked yet, or the terminal cannot).
    static IMAGES: RefCell<Option<Images>> = const { RefCell::new(None) };
}

struct Images {
    picker: Picker,
    /// By formula; `None` if it could not be made (then: Unicode).
    made: HashMap<String, Option<Made>>,
}

struct Made {
    protocol: Protocol,
    /// In cells.
    size: Size,
}

/// Ask the terminal what it can show. Call it once, after entering the
/// alternate screen and before reading keys.
pub fn init() {
    if !worth_asking(|name| std::env::var(name).ok()) {
        return; // images stay off: formulas in Unicode
    }
    let options = QueryStdioOptions {
        timeout: QUERY_TIMEOUT,
        ..Default::default()
    };
    let picker = Picker::from_query_stdio_with_options(options)
        .ok()
        // Half blocks are coloured characters, not images: Unicode reads
        // better.
        .filter(|p| p.protocol_type() != ProtocolType::Halfblocks);
    enable(picker);
}

/// Whether to ask the terminal at all. A terminal that does not answer
/// leaves the question's reader waiting on the keyboard, and it takes the
/// next keys the user presses. So: ask only terminals known to show images
/// and to answer, not inside tmux or Zellij (which may not pass the question
/// on), and let `UPSOLVEP_IMAGES=0` / `1` decide when this guesses wrong.
fn worth_asking(env: impl Fn(&str) -> Option<String>) -> bool {
    match env("UPSOLVEP_IMAGES").as_deref() {
        Some("0") => return false,
        Some("1") => return true,
        _ => {}
    }
    if env("TMUX").is_some() || env("ZELLIJ").is_some() {
        return false;
    }
    let term = env("TERM").unwrap_or_default();
    let program = env("TERM_PROGRAM").unwrap_or_default();
    term == "xterm-kitty"
        || term.contains("ghostty")
        || env("KITTY_WINDOW_ID").is_some()
        || env("WEZTERM_EXECUTABLE").is_some()
        || ["WezTerm", "iTerm.app", "ghostty"].contains(&program.as_str())
}

fn enable(picker: Option<Picker>) {
    let images = picker.map(|picker| Images {
        picker,
        made: HashMap::new(),
    });
    IMAGES.with(|cell| *cell.borrow_mut() = images);
}

/// Forget the images made: the terminal may have dropped them while an
/// editor had it. They are made and sent again when next shown.
pub fn forget() {
    IMAGES.with(|cell| {
        if let Some(images) = cell.borrow_mut().as_mut() {
            images.made.clear();
        }
    });
}

/// The size in cells of the image of `latex`, if images are on and it could
/// be typeset.
pub fn size(latex: &str) -> Option<Size> {
    IMAGES.with(|cell| {
        let mut cell = cell.borrow_mut();
        cell.as_mut()?.get(latex).map(|m| m.size)
    })
}

/// Draw the image of `latex` with its top left corner at (x, y), clipped to
/// the screen. Nothing if there is no image (see `size`).
pub fn draw(frame: &mut Frame, x: u16, y: u16, latex: &str) {
    IMAGES.with(|cell| {
        let mut cell = cell.borrow_mut();
        let Some(made) = cell.as_mut().and_then(|images| images.get(latex)) else {
            return;
        };
        let area = Rect::new(x, y, made.size.width, made.size.height).intersection(frame.area());
        frame.render_widget(Image::new(&made.protocol), area);
    });
}

impl Images {
    fn get(&mut self, latex: &str) -> Option<&Made> {
        if !self.made.contains_key(latex) {
            if self.made.len() >= MAX_KEPT {
                self.made.clear();
            }
            let made = make(&self.picker, latex);
            self.made.insert(latex.to_string(), made);
        }
        self.made.get(latex)?.as_ref()
    }
}

/// The image of `latex`, its em as tall as a cell, never scaled afterwards.
fn make(picker: &Picker, latex: &str) -> Option<Made> {
    let cell = picker.font_size();
    let image = typeset(latex, f32::from(cell.height)).ok()?;
    let cols = image.width().div_ceil(u32::from(cell.width));
    let rows = image.height().div_ceil(u32::from(cell.height));
    let size = Size::new(u16::try_from(cols).ok()?, u16::try_from(rows).ok()?);
    let protocol = picker.new_protocol(image, size, Resize::Fit(None)).ok()?;
    Some(Made { protocol, size })
}

/// RaTeX: parse, lay out (display style) and paint on a transparent
/// background.
fn typeset(latex: &str, em_px: f32) -> Result<DynamicImage, String> {
    let (r, g, b) = COLOR;
    let layout_options = ratex_layout::LayoutOptions::default()
        .with_style(ratex_types::math_style::MathStyle::Display)
        .with_color(ratex_types::color::Color::rgb(r, g, b));
    let render_options = ratex_render::RenderOptions {
        font_size: em_px,
        padding: IMAGE_PADDING,
        background_color: ratex_types::color::Color::new(0.0, 0.0, 0.0, 0.0),
        device_pixel_ratio: 1.0,
        ..Default::default()
    };
    let ast = ratex_parser::parser::parse(latex).map_err(|e| e.to_string())?;
    let layout = ratex_layout::layout(&ast, &layout_options);
    ratex_layout::validate_layout(&layout)?;
    let list = ratex_layout::to_display_list(&layout);
    let png = ratex_render::render_to_png(&list, &render_options)?;
    image::load_from_memory(&png).map_err(|e| e.to_string())
}

/// Turn images on whatever the terminal: cells of 10 x 20 pixels, drawn
/// as half blocks (which a test backend can show).
#[cfg(test)]
pub fn enable_for_test() {
    enable(Some(Picker::halfblocks()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_until_enabled() {
        assert_eq!(size(r"\frac{a}{b}"), None);
        enable_for_test();
        let frac = size(r"\frac{a}{b}").expect("typeset");
        assert!(frac.height >= 2, "a fraction takes several rows: {frac:?}");
        let x = size("x").unwrap();
        assert!(x.width < frac.width + 4 && x.height <= frac.height);
    }

    #[test]
    fn bad_formulas_have_no_image() {
        enable_for_test();
        assert_eq!(size(r"\frac{a"), None);
        assert_eq!(size(r"\notacommand{x}"), None);
    }

    #[test]
    fn which_terminals_are_asked() {
        let ask = |vars: &[(&str, &str)]| {
            let vars: Vec<(String, String)> = vars
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            worth_asking(|name| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()))
        };
        assert!(ask(&[("TERM", "xterm-kitty")]));
        assert!(ask(&[("KITTY_WINDOW_ID", "1"), ("TERM", "xterm-256color")]));
        assert!(ask(&[("TERM_PROGRAM", "WezTerm")]));
        assert!(!ask(&[("TERM", "xterm-256color")]), "unknown terminal");
        assert!(!ask(&[]));
        // Inside a multiplexer, even in kitty.
        assert!(!ask(&[("TERM", "xterm-kitty"), ("ZELLIJ", "0")]));
        assert!(!ask(&[("KITTY_WINDOW_ID", "1"), ("TMUX", "/tmp/x")]));
        // The user decides.
        assert!(!ask(&[("TERM", "xterm-kitty"), ("UPSOLVEP_IMAGES", "0")]));
        assert!(ask(&[("TERM", "foot"), ("UPSOLVEP_IMAGES", "1")]));
    }

    #[test]
    fn kept_and_forgotten() {
        enable_for_test();
        size("x^2");
        let kept = || IMAGES.with(|c| c.borrow().as_ref().unwrap().made.len());
        assert_eq!(kept(), 1);
        size("x^2");
        assert_eq!(kept(), 1, "made once");
        forget();
        assert_eq!(kept(), 0);
    }
}
