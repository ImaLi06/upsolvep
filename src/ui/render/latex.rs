//! LaTeX formulas as Unicode text, for notes in a terminal:
//! `\sum_{i=1}^{n} a_i \le 10^9` → `∑ᵢ₌₁ⁿ aᵢ ≤ 10⁹`.
//!
//! The conversion is done by `techxt`: symbols, scripts, fractions, roots,
//! `\binom`, `\pmod`, `\mathbb`, `\text`, `cases`... Where Unicode has no
//! superscript or subscript for a character, it writes `x_b` or `x_(bc)`.
//! This module sets it up for notes and touches up a few results.

use std::sync::LazyLock;

use techxt::Converter;
use techxt::convert::{LatexlikeXp, UnknownMacroPolicy};
use techxt::mathfmt::{FontStyle, FontStyleKind};

/// Built once (it takes a few milliseconds); `None` if it could not be
/// built, and then formulas are shown as written.
static CONVERTER: LazyLock<Option<Converter<LatexlikeXp>>> = LazyLock::new(|| {
    Converter::builder()
        // Upright letters: the default italic ones (𝑎, 𝑏) are separate
        // Unicode characters that look odd in a terminal font.
        .math_font(FontStyle::Style(FontStyleKind::Upright))
        // A command it does not know is shown, not dropped.
        .unknown_macro(UnknownMacroPolicy::KeepSource)
        .build()
        .ok()
});

/// `src` (the inside of `$...$`) as one line of Unicode text. Shown as
/// written if it cannot be converted, so nothing in the note is lost.
pub fn to_unicode(src: &str) -> String {
    convert(&format!("${src}$"))
        .map(|text| text.replace('\n', " "))
        .unwrap_or_else(|| src.to_string())
}

/// `src` (the inside of `$$...$$`) laid out in two dimensions where it
/// needs to: the rows of `aligned`, the big braces of `cases`, a matrix.
/// The lines keep their alignment; their common indentation is removed.
pub fn display_lines(src: &str) -> Vec<String> {
    let Some(text) = convert(&format!("$${src}$$")) else {
        return vec![src.trim().to_string()];
    };
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let indent = lines
        .iter()
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    lines.iter().map(|l| l[indent..].to_string()).collect()
}

/// `latex` (with its `$` delimiters) converted, or `None` if it cannot be.
fn convert(latex: &str) -> Option<String> {
    let converter = CONVERTER.as_ref()?;
    let text = converter.latex_to_text(latex).ok()?.text;
    Some(touch_up(text.trim_end()))
}

/// Small fixes to what the converter gives.
fn touch_up(text: &str) -> String {
    text
        // 90^\circ: the degree sign, not a raised ring operator.
        .replace("^∘", "°")
        // f'(x): in a formula an apostrophe is a prime.
        .replace('\'', "′")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(cases: &[(&str, &str)]) {
        for (latex, unicode) in cases {
            assert_eq!(to_unicode(latex), *unicode, "{latex}");
        }
    }

    #[test]
    fn symbols_functions_and_scripts() {
        check(&[
            (r"O(n \log n)", "O(n log n)"),
            (r"a_i \le 10^9", "aᵢ ≤ 10⁹"),
            (r"\sum_{i=1}^{n} a_i", "∑ᵢ₌₁ⁿ aᵢ"),
            (
                r"\gcd(a, b) = \gcd(b, a \bmod b)",
                "gcd(a, b) = gcd(b, a mod b)",
            ),
            (r"\alpha \to \infty", "α → ∞"),
            ("10^{-9}", "10⁻⁹"),
            (r"\lfloor n/2 \rfloor", "⌊n/2⌋"),
        ]);
    }

    #[test]
    fn scripts_without_unicode_characters() {
        check(&[("x_b + dp_{i+1}", "x_b + dpᵢ₊₁"), ("2^{2^n}", "2^(2ⁿ)")]);
    }

    #[test]
    fn structures() {
        check(&[
            (r"\frac{n(n+1)}{2}", "(n(n + 1))/2"),
            (r"\sqrt{x+1}", "√(x + 1)"),
            (r"\binom{n}{k}", "(n choose k)"),
            (r"a \equiv b \pmod{m}", "a ≡ b (mod m)"),
            (r"\mathbb{R}", "ℝ"),
            (r"\text{if } x > 0", "if x > 0"),
            (r"\operatorname{lcm}(a,b)", "lcm(a, b)"),
        ]);
    }

    #[test]
    fn touched_up() {
        check(&[(r"90^\circ", "90°"), ("f'(x)", "f′(x)")]);
    }

    #[test]
    fn display_keeps_the_layout() {
        let lines = display_lines(r"\begin{aligned} a &= b + c \\ &= d \end{aligned}");
        assert_eq!(lines, ["a = b + c", "  = d"]);
        let lines = display_lines(r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}");
        assert_eq!(lines, ["⎛ 1  2 ⎞", "⎝ 3  4 ⎠"]);
        // Inline, the same formula takes one line.
        assert!(!to_unicode(r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}").contains('\n'));
        assert_eq!(display_lines(r"x^2"), ["x²"]);
    }

    #[test]
    fn nothing_is_lost() {
        // An unknown command stays, and so does a formula that cannot be
        // parsed.
        assert!(to_unicode(r"\foo{x} + 1").contains(r"\foo"));
        assert_eq!(to_unicode(""), "");
        let broken = to_unicode(r"\frac{a");
        assert!(broken.contains('a'), "{broken}");
    }
}
