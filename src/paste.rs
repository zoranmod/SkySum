//! Strict, bounded input from the Unicode clipboard. No partial pastes.
use crate::calc::{evaluate, Problem, MAX_EXPR};
pub const MAX_UNITS: usize = 512;

pub fn unicode(data: &[u16]) -> Result<String, Problem> {
    let end = data
        .iter()
        .take(MAX_UNITS + 1)
        .position(|&c| c == 0)
        .ok_or(Problem::Length)?;
    let text = String::from_utf16(&data[..end]).map_err(|_| Problem::Paste)?;
    parse(&text)
}

fn number(src: &str, out: &mut String) -> Result<(), Problem> {
    let commas = src.matches(',').count();
    let dots = src.matches('.').count();
    // A single separator is always decimal, just as on the keyboard.
    let decimal = match (commas, dots) {
        (1, 0) => Some(','),
        (0, 1) => Some('.'),
        (1.., 1..) => Some(if src.rfind(',') > src.rfind('.') {
            ','
        } else {
            '.'
        }),
        _ => None,
    };
    let (integer, fraction) = match decimal {
        Some(mark) => src.rsplit_once(mark).ok_or(Problem::Paste)?,
        None => (src, ""),
    };
    if !fraction.bytes().all(|c| c.is_ascii_digit()) || (integer.is_empty() && fraction.is_empty())
    {
        return Err(Problem::Paste);
    }
    if let Some(group) = integer.chars().find(|c| !c.is_ascii_digit()) {
        if Some(group) == decimal {
            return Err(Problem::Paste);
        }
        for (i, part) in integer.split(group).enumerate() {
            if part.is_empty()
                || part.len() > 3
                || (i > 0 && part.len() != 3)
                || !part.bytes().all(|c| c.is_ascii_digit())
            {
                return Err(Problem::Paste);
            }
            out.push_str(part)
        }
    } else if integer.is_empty() {
        out.push('0')
    } else {
        out.push_str(integer)
    }
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction)
    }
    Ok(())
}

fn parse(raw: &str) -> Result<String, Problem> {
    let raw = raw.trim();
    let raw = raw.strip_suffix('=').unwrap_or(raw).trim_end();
    let mut ascii = String::with_capacity(raw.len());
    for ch in raw.chars() {
        ascii.push(match ch {
            '0'..='9' | '.' | ',' | '+' | '-' | '*' | '/' | '%' | '(' | ')' => ch,
            '−' => '-',
            '×' | 'x' | 'X' => '*',
            '÷' => '/',
            ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}' => ' ',
            _ => return Err(Problem::Paste),
        });
    }
    let mut out = String::with_capacity(ascii.len().min(MAX_EXPR));
    for part in ascii.split_inclusive(['+', '-', '/', '*', '%', '(', ')']) {
        let part = part.trim();
        let op = part
            .as_bytes()
            .last()
            .copied()
            .filter(|b| b"+-*/%()".contains(b));
        let digits = part[..part.len() - usize::from(op.is_some())].trim();
        if !digits.is_empty() {
            number(digits, &mut out)?
        }
        if let Some(op) = op {
            out.push(op as char)
        }
        if out.len() > MAX_EXPR {
            return Err(Problem::Length);
        }
    }
    evaluate(&out).map_err(|e| {
        if e == Problem::Incomplete {
            Problem::Paste
        } else {
            e
        }
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc::number as formatted;
    #[test]
    fn localized_numbers_and_formulas() {
        for (text, expected) in [
            (" 1.234,50 × 2 =\r\n", "2469"),
            ("1,234.50 ÷ 2", "617.25"),
            ("1\u{a0}234,50 + 10%", "1357.95"),
            ("1\u{202f}234\u{202f}567,80", "1234567.8"),
            ("−0,125 × 4", "-0.5"),
            ("12,5x3", "37.5"),
            ("1.234", "1.234"),
            ("1,234", "1.234"),
            ("1.234.567", "1234567"),
            ("1,234,567", "1234567"),
            ("(1 234,50 − 234,50) × 1.2", "1200"),
            (",5+.25", "0.75"),
        ] {
            let clean = parse(text).unwrap();
            assert_eq!(formatted(evaluate(&clean).unwrap()), expected, "{text}");
        }
    }
    #[test]
    fn reject_whole_invalid_paste() {
        for text in [
            "",
            "1,a",
            "23+",
            "1 2",
            "1,234,56",
            "1,2,345.0",
            "1.2.3",
            "1,23.40",
            "1.2,00",
            "12'000",
            "5/0",
            "1\t234",
            "1\n234",
            "=SUM(2,3)",
            "1e10",
            "2^5",
            "12;30",
            "(1+2",
            "1 234,5 6",
            "23.4.56",
            "1.2 + 3 €",
            "3==",
            "==",
            "1 +()",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        assert_eq!(unicode(&[0xd800, 0]), Err(Problem::Paste));
        assert_eq!(unicode(&[49, 50]), Err(Problem::Length));
        assert_eq!(unicode(&[49, 50, 0, 99]), Ok("12".into()));
        assert_eq!(unicode(&[49; MAX_UNITS + 2]), Err(Problem::Length));
    }
}
