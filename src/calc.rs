//! Fixed-point decimal arithmetic. User input never passes through a float.
// Nine user-facing decimals plus nine guard digits until the expression
// finishes. For example, 1 / 3 × 3 displays 1. A confirmed value copied to
// another calculator uses precisely the digits visible on screen.
const UNIT: i128 = 1_000_000_000;
const SCALE: i128 = UNIT * UNIT;
const LIMIT: i128 = 1_000_000_000_000_000 * UNIT;
pub const MAX_EXPR: usize = 128;
pub const MAX_DEPTH: usize = 16;
pub const PLACES: usize = 9;
pub const INTEGERS: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Incomplete,
    DivideByZero,
    OutOfRange,
    Precision,
    Digits,
    Length,
    Depth,
    Paste,
    Clipboard,
}

impl Problem {
    pub fn message(self) -> &'static str {
        match self {
            Self::Incomplete => "Check calculation",
            Self::DivideByZero => "Cannot divide by zero",
            Self::OutOfRange => "Number too large",
            Self::Precision => "Up to 9 decimal places",
            Self::Digits => "Up to 15 integer digits",
            Self::Length => "Calculation too long",
            Self::Depth => "Too many parentheses",
            Self::Paste => "Paste a number or calculation",
            Self::Clipboard => "Clipboard unavailable",
        }
    }
}

type Value = Result<i128, Problem>;

fn round(n: i128, d: i128) -> Value {
    if d == 0 {
        return Err(Problem::DivideByZero);
    }
    let q = n.checked_div(d).ok_or(Problem::OutOfRange)?;
    let r = (n % d).unsigned_abs();
    if r >= d.unsigned_abs().div_ceil(2) {
        q.checked_add(n.signum() * d.signum())
            .ok_or(Problem::OutOfRange)
    } else {
        Ok(q)
    }
}

// Split the operands at the decimal point. Only the product of the two
// fractional parts needs rounding, and it always fits in i128.
fn product(a: i128, b: i128) -> Value {
    let (whole, fraction) = (a / SCALE, a % SCALE);
    let tail = round(fraction * (b % SCALE), SCALE)?;
    whole
        .checked_mul(b)
        .and_then(|v| v.checked_add(fraction * (b / SCALE)))
        .and_then(|v| v.checked_add(tail))
        .ok_or(Problem::OutOfRange)
}

fn quotient(a: i128, b: i128) -> Value {
    if b == 0 {
        return Err(Problem::DivideByZero);
    }
    if let Some(scaled) = a.checked_mul(SCALE) {
        return round(scaled, b);
    }
    // A large numerator might overflow when scaled, even for a tiny
    // quotient. A divisor is a literal or a complete, range-checked group.
    let mut q = a.checked_div(b).ok_or(Problem::OutOfRange)?;
    let mut r = a % b;
    for _ in 0..2 * PLACES {
        r = r.checked_mul(10).ok_or(Problem::OutOfRange)?;
        q = q
            .checked_mul(10)
            .and_then(|v| v.checked_add(r / b))
            .ok_or(Problem::OutOfRange)?;
        r %= b;
    }
    q.checked_add(round(r, b)?).ok_or(Problem::OutOfRange)
}

struct Parser<'a> {
    s: &'a [u8],
}

impl Parser<'_> {
    fn take(&mut self, c: u8) -> bool {
        if self.s.first() != Some(&c) {
            return false;
        }
        self.s = &self.s[1..];
        true
    }

    fn literal(&mut self) -> Value {
        let mut n = 0i128;
        let mut digits = 0;
        let mut places = 0;
        let mut decimal = false;
        while let Some(&c) = self.s.first() {
            if c == b'.' && !decimal {
                decimal = true;
            } else if c.is_ascii_digit() {
                if decimal {
                    places += 1;
                    if places > PLACES {
                        return Err(Problem::Precision);
                    }
                } else if digits >= INTEGERS {
                    return Err(Problem::Digits);
                }
                n = n * 10 + (c - b'0') as i128;
                digits += 1;
            } else {
                break;
            }
            self.s = &self.s[1..];
        }
        if digits == 0 {
            return Err(Problem::Incomplete);
        }
        Ok(n * 10i128.pow((2 * PLACES - places) as u32))
    }

    fn group(&mut self, depth: usize) -> Value {
        if depth > MAX_DEPTH {
            return Err(Problem::Depth);
        }
        let (mut sum, mut term, mut op) = (0i128, 0i128, b'+');
        let mut first = true;
        loop {
            let neg = self.take(b'-');
            let mut v = if self.take(b'(') {
                let x = self.group(depth + 1)?;
                if !self.take(b')') {
                    return Err(Problem::Incomplete);
                }
                x
            } else {
                self.literal()?
            };
            if neg {
                v = -v;
            }
            if self.take(b'%') {
                // A leading sign is not an addition. In particular, -5% is -0.05.
                v = if !first && matches!(op, b'+' | b'-') {
                    let subtotal = sum.checked_add(term).ok_or(Problem::OutOfRange)?;
                    round(product(subtotal, v)?, 100)?
                } else {
                    round(v, 100)?
                }
            }
            match op {
                b'+' | b'-' => {
                    sum = sum.checked_add(term).ok_or(Problem::OutOfRange)?;
                    term = if op == b'-' {
                        v.checked_neg().ok_or(Problem::OutOfRange)?
                    } else {
                        v
                    };
                }
                b'*' => term = product(term, v)?,
                b'/' => term = quotient(term, v)?,
                _ => return Err(Problem::Incomplete),
            }
            first = false;
            match self.s.first() {
                None | Some(b')') => {
                    return sum
                        .checked_add(term)
                        .filter(|x| x.unsigned_abs() < (LIMIT * UNIT) as u128)
                        .ok_or(Problem::OutOfRange)
                }
                Some(&next @ (b'+' | b'-' | b'*' | b'/')) => {
                    op = next;
                    self.s = &self.s[1..];
                }
                _ => return Err(Problem::Incomplete),
            }
        }
    }
}

pub fn evaluate(expr: &str) -> Value {
    if expr.len() > MAX_EXPR {
        return Err(Problem::Length);
    }
    let mut parser = Parser { s: expr.as_bytes() };
    let n = parser.group(0)?;
    if !parser.s.is_empty() {
        return Err(Problem::Incomplete);
    }
    let answer = round(n, UNIT)?;
    if answer.unsigned_abs() >= LIMIT as u128 {
        return Err(Problem::OutOfRange);
    }
    Ok(answer)
}

pub fn number(v: i128) -> String {
    let n = v.unsigned_abs();
    let unit = UNIT as u128;
    let sign = if v < 0 { "-" } else { "" };
    if n.is_multiple_of(unit) {
        return format!("{sign}{}", n / unit);
    }
    let mut s = format!("{sign}{}.{:09}", n / unit, n % unit);
    s.truncate(s.trim_end_matches('0').len());
    s
}

pub fn pretty(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    let mut decimal = false;
    let mut unary = true;
    for (i, c) in s.char_indices() {
        match c {
            '.' => {
                decimal = true;
                out.push(',')
            }
            '+' | '-' | '*' | '/' => {
                decimal = false;
                out.push_str(match c {
                    '+' => " + ",
                    '-' if unary => "−",
                    '-' => " − ",
                    '*' => " × ",
                    _ => " ÷ ",
                })
            }
            '(' | ')' | '%' => {
                decimal = false;
                out.push(c);
            }
            _ => {
                out.push(c);
                if !decimal && c.is_ascii_digit() {
                    let left = s[i + 1..].bytes().take_while(u8::is_ascii_digit).count();
                    if left > 0 && left.is_multiple_of(3) {
                        out.push('.')
                    }
                }
            }
        }
        unary = "+-*/(".contains(c)
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arithmetic() {
        for (s, n) in [
            ("2+3*4", "14"),
            ("0.1+0.2", "0.3"),
            ("-4/-2", "2"),
            ("250+12%", "280"),
            ("400-10%", "360"),
            ("22*5%", "1.1"),
            ("1/3", "0.333333333"),
            ("-5%", "-0.05"),
            ("(-10%)", "-0.1"),
            ("2*(3+4)", "14"),
            ("-(2+3)*-4", "20"),
            ("1--2", "3"),
            ("100-10%-10%", "81"),
            ("200+(2+3)%", "210"),
            ("1/3*3", "1"),
            ("(1/3)*3", "1"),
            ("1/3+1/3+1/3", "1"),
            ("10/7*7", "10"),
            ("1/6*6", "1"),
            ("1/10000000000*10", "0.000000001"),
            ("1/3+1/3", "0.666666667"),
            ("0.000000001/2*2", "0.000000001"),
            ("123456789012345.678901234/7*7", "123456789012345.678901234"),
            ("999999999999999/-3", "-333333333333333"),
            ("-999999999999999.999999998/-2", "499999999999999.999999999"),
            (
                "-123456789012345.123456789*0.1",
                "-12345678901234.512345679",
            ),
            ("999999999999999.999999999-100%", "0"),
            ("999999999999999/999999999999999.999999999", "1"),
            ("0.000000001/2", "0.000000001"),
            ("-0.000000001/2", "-0.000000001"),
            ("999999999999999.999999999", "999999999999999.999999999"),
            ("999999999999999*100/100", "999999999999999"),
        ] {
            assert_eq!(number(evaluate(s).unwrap()), n, "{s}")
        }
        for s in [
            "1/0",
            "2+",
            "3..4",
            "",
            "1.0000000001",
            "2**3",
            "-",
            "2(3)",
            "()",
            "5)",
            "1%2",
            "0.1.0",
            "(1",
            "×",
            "1 / 2",
        ] {
            assert!(evaluate(s).is_err(), "{s}")
        }
        assert_eq!(pretty("1240.5+18*2"), "1.240,5 + 18 × 2");
        assert_eq!(pretty("(-2+3000)*-12"), "(−2 + 3.000) × −12");
    }
    #[test]
    fn error_reasons() {
        for s in ["1/0+3", "3/(1-1)", "-1/-0.000000000", "5/0%"] {
            assert_eq!(evaluate(s), Err(Problem::DivideByZero), "{s}")
        }
        assert_eq!(evaluate("999999999999999+1"), Err(Problem::OutOfRange));
        for expr in [
            "999999999999999/0.000000001",
            "999999999999999*999999999999999",
            "999999999999999.999999999+0.000000001/2",
            "999999999999999+999999999999999%",
        ] {
            assert_eq!(evaluate(expr), Err(Problem::OutOfRange), "{expr}");
        }
        assert_eq!(evaluate("1.1111111111"), Err(Problem::Precision));
        assert_eq!(evaluate("9999999999999999"), Err(Problem::Digits));
        assert_eq!(evaluate(&"1".repeat(MAX_EXPR + 1)), Err(Problem::Length));
        assert_eq!(
            evaluate(&format!("{}1{}", "(".repeat(17), ")".repeat(17))),
            Err(Problem::Depth)
        );
    }
    #[test]
    fn fixed_point_round_trip() {
        for n in [-1_234_567, -1, 0, 1, 100, 999_999_999_999_999i128] {
            for fraction in [0, 1, 50, 9999, 99_900_000, 999_999_999] {
                let v = n * UNIT + fraction;
                assert_eq!(evaluate(&number(v)), Ok(v));
            }
        }
    }
}
