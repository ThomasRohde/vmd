use std::sync::OnceLock;

use latex_rust::{Color, Dim, MathFont, SvgOptions};

use crate::diagrams::DiagramRenderResult;

use super::rasterize_svg_to_png;

/// Lazily loaded embedded STIX Two Math font (0 ms cold-open cost when unused).
fn shared_math_font() -> Result<&'static MathFont, String> {
    static FONT: OnceLock<Result<MathFont, String>> = OnceLock::new();
    match FONT.get_or_init(|| MathFont::stix_two_math().map_err(|e| e.to_string())) {
        Ok(font) => Ok(font),
        Err(err) => Err(err.clone()),
    }
}

fn theme_math_color(dark_mode: bool) -> Color {
    if dark_mode {
        Color::rgb(228, 228, 231) // crisp Dark+ foreground (#e4e4e7)
    } else {
        Color::rgb(24, 24, 27) // crisp Light+ foreground (#18181b)
    }
}

/// Validates LaTeX math syntax in pure Rust via `latex-rust`.
pub fn validate_latex(tex: &str) -> Result<(), String> {
    let trimmed = tex.trim();
    if trimmed.is_empty() {
        return Err("Empty LaTeX math expression".to_string());
    }
    latex_rust::parse(trimmed)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Renders a display-mode LaTeX math expression (`$$...$$` or ```math) to self-contained SVG.
pub fn render_display_svg(tex: &str, dark_mode: bool) -> Result<String, String> {
    let trimmed = tex.trim();
    if trimmed.is_empty() {
        return Err("Empty LaTeX math expression".to_string());
    }
    let font = shared_math_font()?;
    let mut opt = SvgOptions::new();
    opt.font_size_pt = Dim::from_i64(20);
    opt.color = theme_math_color(dark_mode);
    opt.display = true;

    latex_rust::latex_to_svg(trimmed, font, &opt).map_err(|e| e.to_string())
}

/// Renders a display-mode LaTeX math expression to a HiDPI transparent PNG.
pub fn render_display_png(
    tex: &str,
    dark_mode: bool,
    scale: f32,
) -> Result<DiagramRenderResult, String> {
    let svg = render_display_svg(tex, dark_mode)?;
    rasterize_svg_to_png(&svg, scale, 12.0)
}

/// Renders an inline-mode LaTeX math expression (`$...$`) to self-contained SVG.
pub fn render_inline_svg(tex: &str, dark_mode: bool, font_size_pt: i64) -> Result<String, String> {
    let trimmed = tex.trim();
    if trimmed.is_empty() {
        return Err("Empty inline LaTeX expression".to_string());
    }
    let font = shared_math_font()?;
    let mut opt = SvgOptions::new();
    opt.font_size_pt = Dim::from_i64(font_size_pt.clamp(10, 28));
    opt.color = theme_math_color(dark_mode);
    opt.display = false;

    latex_rust::latex_to_svg(trimmed, font, &opt).map_err(|e| e.to_string())
}

/// Renders an inline-mode LaTeX math expression to a tight HiDPI PNG for hybrid inline chips.
#[allow(dead_code)]
pub fn render_inline_png(
    tex: &str,
    dark_mode: bool,
    font_size_pt: i64,
    scale: f32,
) -> Result<DiagramRenderResult, String> {
    let svg = render_inline_svg(tex, dark_mode, font_size_pt)?;
    rasterize_svg_to_png(&svg, scale, 2.0)
}

/// Returns `true` when an inline `$...$` expression benefits from full typeset rasterization
/// (fractions, radicals, big operators, matrices, accents) rather than sleek Unicode typography.
pub fn is_complex_inline_math(tex: &str) -> bool {
    const COMPLEX_TOKENS: &[&str] = &[
        "\\frac",
        "\\dfrac",
        "\\tfrac",
        "\\sqrt",
        "\\sum",
        "\\prod",
        "\\int",
        "\\oint",
        "\\lim",
        "\\binom",
        "\\begin",
        "\\overline",
        "\\underline",
        "\\widehat",
        "\\widetilde",
        "\\vec",
        "\\hat",
        "\\bar",
        "\\dot",
        "\\ddot",
        "\\mathbb",
        "\\mathcal",
        "\\mathfrak",
        "\\left",
    ];
    COMPLEX_TOKENS.iter().any(|tok| tex.contains(tok))
}

/// Converts simple LaTeX math into crisp readable Unicode typography (Greek letters, arrows,
/// math operators, superscripts & subscripts) for inline text flow, search indexing, and outlines.
pub fn latex_to_unicode_text(tex: &str) -> String {
    let chars: Vec<char> = tex.trim().chars().collect();
    let mut out = String::with_capacity(tex.len());
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '\\' => {
                let start = i;
                i += 1;
                if i < chars.len() && chars[i].is_ascii_alphabetic() {
                    while i < chars.len() && chars[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let cmd: String = chars[start..i].iter().collect();
                    match cmd.as_str() {
                        "\\text" | "\\mathrm" | "\\mathbf" | "\\mathit" | "\\operatorname" => {
                            if let Some((group, next_i)) = read_braced(&chars, i) {
                                out.push_str(&group);
                                i = next_i;
                            }
                        }
                        "\\frac" | "\\dfrac" | "\\tfrac" => {
                            if let Some((num, n1)) = read_braced(&chars, i)
                                && let Some((den, n2)) = read_braced(&chars, n1)
                            {
                                out.push('(');
                                out.push_str(&latex_to_unicode_text(&num));
                                out.push_str(")/(");
                                out.push_str(&latex_to_unicode_text(&den));
                                out.push(')');
                                i = n2;
                                continue;
                            }
                            out.push_str(&cmd);
                        }
                        "\\sqrt" => {
                            if let Some((body, next_i)) = read_braced(&chars, i) {
                                out.push('√');
                                out.push('(');
                                out.push_str(&latex_to_unicode_text(&body));
                                out.push(')');
                                i = next_i;
                            } else {
                                out.push('√');
                            }
                        }
                        "\\quad" | "\\qquad" => out.push_str("  "),
                        "\\," | "\\;" | "\\:" => out.push(' '),
                        "\\!" => {}
                        "\\left" | "\\right" => {}
                        _ => {
                            if let Some(entry) = latex_rust::lookup(&cmd) {
                                out.push_str(entry.glyph);
                            } else if let Some(sym) = extra_symbol_fallback(&cmd) {
                                out.push_str(sym);
                            } else {
                                out.push_str(&cmd[1..]);
                            }
                        }
                    }
                } else if i < chars.len() {
                    // Escaped punctuation like \{, \}, \%, \,
                    let esc = chars[i];
                    i += 1;
                    match esc {
                        ',' | ';' | ':' | ' ' => out.push(' '),
                        '!' => {}
                        _ => out.push(esc),
                    }
                }
            }
            '^' => {
                i += 1;
                if let Some((group, next_i)) = read_script_arg(&chars, i) {
                    let rendered = latex_to_unicode_text(&group);
                    if let Some(sup) = to_superscript(&rendered) {
                        out.push_str(&sup);
                    } else {
                        out.push('^');
                        out.push_str(&rendered);
                    }
                    i = next_i;
                } else {
                    out.push('^');
                }
            }
            '_' => {
                i += 1;
                if let Some((group, next_i)) = read_script_arg(&chars, i) {
                    let rendered = latex_to_unicode_text(&group);
                    if let Some(sub) = to_subscript(&rendered) {
                        out.push_str(&sub);
                    } else {
                        out.push('_');
                        out.push_str(&rendered);
                    }
                    i = next_i;
                } else {
                    out.push('_');
                }
            }
            '{' | '}' => {
                i += 1;
            }
            '-' => {
                out.push('−');
                i += 1;
            }
            _ => {
                out.push(ch);
                i += 1;
            }
        }
    }

    out.trim().to_string()
}

fn read_braced(chars: &[char], mut i: usize) -> Option<(String, usize)> {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i >= chars.len() || chars[i] != '{' {
        return None;
    }
    i += 1;
    let mut depth = 1usize;
    let mut out = String::new();
    while i < chars.len() {
        let ch = chars[i];
        i += 1;
        match ch {
            '{' => {
                depth += 1;
                out.push(ch);
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((out, i));
                }
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    Some((out, i))
}

fn read_script_arg(chars: &[char], mut i: usize) -> Option<(String, usize)> {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i >= chars.len() {
        return None;
    }
    if chars[i] == '{' {
        read_braced(chars, i)
    } else if chars[i] == '\\' {
        let start = i;
        i += 1;
        while i < chars.len() && chars[i].is_ascii_alphabetic() {
            i += 1;
        }
        Some((chars[start..i].iter().collect(), i))
    } else {
        Some((chars[i].to_string(), i + 1))
    }
}

fn to_superscript(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let mapped = match ch {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '+' => '⁺',
            '-' | '−' => '⁻',
            '=' => '⁼',
            '(' => '⁽',
            ')' => '⁾',
            'n' => 'ⁿ',
            'i' => 'ⁱ',
            'k' => 'ᵏ',
            'T' => 'ᵀ',
            _ => return None,
        };
        out.push(mapped);
    }
    Some(out)
}

fn to_subscript(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let mapped = match ch {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            '+' => '₊',
            '-' | '−' => '₋',
            '=' => '₌',
            '(' => '₍',
            ')' => '₎',
            'a' => 'ₐ',
            'e' => 'ₑ',
            'i' => 'ᵢ',
            'j' => 'ⱼ',
            'k' => 'ₖ',
            'm' => 'ₘ',
            'n' => 'ₙ',
            'o' => 'ₒ',
            'p' => 'ₚ',
            'r' => 'ᵣ',
            's' => 'ₛ',
            't' => 'ₜ',
            'u' => 'ᵤ',
            'v' => 'ᵥ',
            'x' => 'ₓ',
            _ => return None,
        };
        out.push(mapped);
    }
    Some(out)
}

fn extra_symbol_fallback(cmd: &str) -> Option<&'static str> {
    match cmd {
        "\\to" | "\\rightarrow" => Some("→"),
        "\\leftarrow" => Some("←"),
        "\\Rightarrow" | "\\implies" => Some("⇒"),
        "\\iff" | "\\Leftrightarrow" => Some("⇔"),
        "\\mapsto" => Some("↦"),
        "\\leq" | "\\le" => Some("≤"),
        "\\geq" | "\\ge" => Some("≥"),
        "\\neq" | "\\ne" => Some("≠"),
        "\\approx" => Some("≈"),
        "\\equiv" => Some("≡"),
        "\\times" => Some("×"),
        "\\cdot" => Some("·"),
        "\\pm" => Some("±"),
        "\\infty" => Some("∞"),
        "\\in" => Some("∈"),
        "\\notin" => Some("∉"),
        "\\subset" => Some("⊂"),
        "\\subseteq" => Some("⊆"),
        "\\cup" => Some("∪"),
        "\\cap" => Some("∩"),
        "\\forall" => Some("∀"),
        "\\exists" => Some("∃"),
        "\\partial" => Some("∂"),
        "\\nabla" => Some("∇"),
        "\\dots" | "\\ldots" | "\\cdots" => Some("…"),
        "\\log" => Some("log"),
        "\\ln" => Some("ln"),
        "\\sin" => Some("sin"),
        "\\cos" => Some("cos"),
        "\\tan" => Some("tan"),
        "\\exp" => Some("exp"),
        "\\max" => Some("max"),
        "\\min" => Some("min"),
        "\\arg" => Some("arg"),
        "\\lim" => Some("lim"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_display_latex_to_svg_and_png() {
        let tex = r"\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}";
        let svg = render_display_svg(tex, true).expect("latex display svg should render");
        assert!(svg.contains("<svg") && svg.contains("<path"));

        let png = render_display_png(tex, true, 2.0).expect("latex display png should render");
        assert!(png.png_bytes.len() > 200);
        assert!(png.logical_width > 20.0);
        assert!(png.logical_height > 10.0);
    }

    #[test]
    fn validates_latex_syntax() {
        assert!(validate_latex(r"\frac{a + b}{c}").is_ok());
        assert!(validate_latex(r"\frac{1}").is_err());
    }

    #[test]
    fn converts_simple_latex_to_unicode() {
        assert_eq!(latex_to_unicode_text(r"E = mc^2"), "E = mc²");
        assert_eq!(latex_to_unicode_text(r"\alpha_1 + \beta_2"), "α₁ + β₂");
        assert!(is_complex_inline_math(r"\frac{1}{2}"));
        assert!(!is_complex_inline_math(r"x^2 + y^2"));
    }
}
