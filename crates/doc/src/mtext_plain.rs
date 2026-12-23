//! The text an MTEXT shows, without its formatting codes, and how much its inline heights and widths make it larger: the box of an MTEXT
//! ([`crate::entity_bounds`]) counts the characters shown, not the codes.

use craft_dxf::mtext::unescape_codes;
use craft_dxf::mtext_tokens::{StackMode, Token, Tokens};

/// Strip MTEXT formatting codes to plain text with `\n` paragraph breaks.
/// Stacked fractions `\S1/2;` become `1/2`; `\~` is a space; braces are dropped.
pub fn plain_mtext(s: &str) -> String {
    let s = unescape_codes(s);
    let s = s.as_ref();
    let mut out = String::with_capacity(s.len());
    for token in Tokens::new(s, StackMode::Plain) {
        match token {
            Token::Control('P' | 'N') => out.push('\n'),
            Token::Control('~') => out.push(' '),
            Token::Control(c @ ('\\' | '{' | '}')) => out.push(c),
            Token::Stack(raw) => {
                let stack: String = raw.chars().map(|c| if matches!(c, '^' | '#') { '/' } else { c }).collect();
                if out.chars().last().is_some_and(|c| c.is_ascii_digit()) && stack.starts_with(|c: char| c.is_ascii_digit()) {
                    out.push(' ');
                }
                out.push_str(stack.trim_end_matches('/'));
            }
            // An unknown code or a malformed `\U+` / `\M+` is shown as typed, as AutoCAD shows it:
            // keep the backslash and read the code as text. A trailing lone backslash is dropped.
            Token::Unknown(c) => {
                out.push('\\');
                if c != '\r' {
                    out.push(c);
                }
            }
            Token::Char('\r') => {}
            Token::Char(c) => out.push(c),
            _ => {}
        }
    }
    out
}

/// The largest height and width an MTEXT's inline codes give its characters, as factors of its own height and width: `\H2x;` (twice the
/// height), `\H0.6;` (an absolute height, over `height`), `\W1.5;`. At least 1, at most 100.
pub fn mtext_size_factors(s: &str, height: f64) -> (f64, f64) {
    let (mut h, mut w) = (1.0_f64, 1.0_f64);
    for token in Tokens::new(s, StackMode::Plain) {
        if let Token::Argument(c @ ('H' | 'W'), arg) = token {
            let arg = arg.trim();
            let (num, relative) = match arg.strip_suffix(['x', 'X']) {
                Some(n) => (n, true),
                None => (arg, c == 'W'),
            };
            let Ok(v) = num.trim().parse::<f64>() else { continue };
            let f = if relative { v } else if height > 0.0 { v / height } else { 1.0 };
            if f.is_finite() {
                if c == 'H' { h = h.max(f) } else { w = w.max(f) }
            }
        }
    }
    (h.min(100.0), w.min(100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_formatting() {
        assert_eq!(plain_mtext("{\\fArial|b1;Bold}\\Pline 2"), "Bold\nline 2");
        assert_eq!(plain_mtext("1\\S1/2;\""), "1 1/2\"");
        assert_eq!(plain_mtext("a\\~b\\\\c"), "a b\\c");
        assert_eq!(plain_mtext("\\H2.5x;Big"), "Big");
        assert_eq!(plain_mtext("unterminated \\H2"), "unterminated ");
        assert_eq!(plain_mtext("\\U+0041B \\U+00E8"), "AB è");
        assert_eq!(plain_mtext("\\U+12"), "\\U+12", "a short escape is shown as typed");
        assert_eq!(plain_mtext("\\A1;{\\pqc;\\fMalgun Gothic Semilight|b0|i0|c0|p34;16}"), "16");
    }

    #[test]
    fn inline_heights_and_widths_enlarge_the_text() {
        assert_eq!(mtext_size_factors("16", 0.3), (1.0, 1.0));
        assert_eq!(mtext_size_factors("\\H2x;16", 0.3), (2.0, 1.0));
        assert!((mtext_size_factors("{\\H0.6;16}", 0.3).0 - 2.0).abs() < 1e-9);
        assert_eq!(mtext_size_factors("\\W1.5;16\\W0.8;", 0.3), (1.0, 1.5));
        assert_eq!(mtext_size_factors("\\H0.5x;small", 0.3), (1.0, 1.0), "smaller text keeps the box");
    }
}
