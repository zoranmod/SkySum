//! Editing state is per calculator. No clipboard or Win32 calls in this file.
use super::*;
use std::collections::VecDeque;

const STEPS: usize = 32;
const OPERATORS: [char; 4] = ['+', '-', '*', '/'];
#[derive(Clone, PartialEq, Eq)]
struct Snapshot {
    line: String,
    done: bool,
}
#[derive(Default)]
pub struct Edits {
    back: VecDeque<Snapshot>,
    forward: Vec<Snapshot>,
}

fn open_groups(s: &str) -> usize {
    s.bytes()
        .filter(|&b| b == b'(')
        .count()
        .saturating_sub(s.bytes().filter(|&b| b == b')').count())
}
fn complete(s: &str) -> Result<String, Problem> {
    let n = open_groups(s);
    if s.len() + n > MAX_EXPR {
        return Err(Problem::Length);
    }
    let mut result = s.to_owned();
    result.extend(std::iter::repeat_n(')', n));
    Ok(result)
}

fn unary_minus(s: &str) -> bool {
    s.strip_suffix('-')
        .is_some_and(|p| p.is_empty() || p.ends_with(OPERATORS) || p.ends_with('('))
}

fn toggle_sign(line: &mut String) {
    let value = line.trim_end_matches('%');
    let mut at = value.len();
    if value.ends_with(')') {
        let mut depth = 0;
        for (i, c) in value.char_indices().rev() {
            if c == ')' {
                depth += 1;
            }
            if c == '(' {
                depth -= 1;
                if depth == 0 {
                    at = i;
                    break;
                }
            }
        }
    } else {
        while at > 0 && matches!(value.as_bytes()[at - 1], b'0'..=b'9' | b'.') {
            at -= 1
        }
    }
    if unary_minus(&line[..at]) {
        line.remove(at - 1);
    } else {
        line.insert(at, '-');
    }
}

impl Panel {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            line: self.expr.clone(),
            done: self.done,
        }
    }
    fn reset_feedback(&mut self) {
        self.scroll = 0;
        self.focus = 0;
        self.copied = false;
        self.motion.hint = None;
        self.notice = None;
    }
    fn changed(&mut self, prev: Snapshot) {
        if self.expr == prev.line && self.done == prev.done {
            return;
        }
        if self.edits.back.len() == STEPS {
            self.edits.back.pop_front();
        }
        self.edits.back.push_back(prev);
        self.edits.forward.clear();
    }
    pub fn undo(&mut self, redo: bool) {
        self.reset_feedback();
        let dest = if redo {
            self.edits.forward.pop()
        } else {
            self.edits.back.pop_back()
        };
        if let Some(dest) = dest {
            let current = self.snapshot();
            if redo {
                self.edits.back.push_back(current)
            } else {
                self.edits.forward.push(current)
            }
            self.expr = dest.line;
            self.done = dest.done;
            self.motion.reveal = Some(now());
        }
    }
    pub fn pan(&mut self, key: usize) {
        let max =
            (pretty(&self.expr).chars().count() + if self.done { 2 } else { 0 }).saturating_sub(24);
        self.scroll = match key {
            36 => max,
            37 => (self.scroll + 6).min(max),
            39 => self.scroll.saturating_sub(6),
            _ => 0,
        };
    }
    pub fn entry(&self) -> &str {
        let s = self.expr.trim_end_matches(['+', '-', '*', '/', '(', ')']);
        let mut start = s.len();
        for (i, c) in s.char_indices().rev() {
            if c.is_ascii_digit() || matches!(c, '.' | '%') {
                start = i
            } else {
                if c == '-' && (i == 0 || s[..i].ends_with(['+', '-', '/', '*', '('])) {
                    start = i
                }
                break;
            }
        }
        if start == s.len() {
            "0"
        } else {
            &s[start..]
        }
    }
    pub fn input(&mut self, k: char) {
        if let Some(i) = BUTTON_CHARS.find(k) {
            self.motion.tap(10 + i as i32, now())
        }
        self.key(k);
        if self.done && k == '=' && self.notice.is_none() {
            self.motion.reveal = Some(now())
        }
    }
    pub fn result(&self) -> Result<i128, Problem> {
        if self.expr.is_empty() {
            return Ok(0);
        }
        let s = if self.done {
            self.expr.as_str()
        } else {
            self.expr.trim_end_matches(OPERATORS)
        };
        if s.is_empty() {
            return Err(Problem::Incomplete);
        }
        if s.contains('(') && !self.done {
            evaluate(&complete(s)?)
        } else {
            evaluate(s)
        }
    }
    #[cfg(test)]
    pub fn bad(&self) -> bool {
        self.result().is_err() || self.notice.is_some()
    }
    #[cfg(test)]
    pub fn value(&self) -> String {
        number(self.result().unwrap())
    }

    pub fn save(&mut self) -> Option<(String, String)> {
        self.reset_feedback();
        if self.expr.is_empty() {
            return None;
        }
        let prev = self.snapshot();
        let completed = complete(&self.expr).and_then(|expr| Ok((number(evaluate(&expr)?), expr)));
        let (n, expr) = match completed {
            Ok(x) => x,
            Err(error) => {
                self.done = true;
                self.changed(prev);
                self.notice = Some(error);
                return None;
            }
        };
        self.expr = expr;
        self.done = true;
        self.changed(prev);
        let pair = (self.expr.clone(), n);
        self.history.record(&pair.0, &pair.1);
        Some(pair)
    }
    pub fn recall(&mut self, i: usize) {
        if let Some(expr) = self.history.expression(i) {
            let prev = self.snapshot();
            links::edit(self);
            self.expr = expr;
            self.done = true;
            self.changed(prev);
            self.reset_feedback();
            self.motion.reveal = Some(now());
        }
    }
    /// A pasted formula after an operator is a single operand. Keep the whole
    /// previous line if the combined expression would exceed the input limits.
    pub fn insert(&mut self, n: &str) {
        self.reset_feedback();
        let mut line = if !self.done && (self.expr.ends_with(OPERATORS) || self.expr.ends_with('('))
        {
            self.expr.clone()
        } else {
            String::new()
        };
        // Keep a percentage relative to the preceding subtotal (200 + 10%).
        // A compound paste is a single operand: 2 × [3 + 4] = 14.
        let mut depth = 0;
        let compound = n.trim_start_matches('-').bytes().any(|c| {
            match c {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'+' | b'-' | b'*' | b'/' if depth == 0 => return true,
                _ => {}
            }
            false
        });
        if !line.is_empty() && compound {
            line.push('(');
            line.push_str(n);
            line.push(')');
        } else if unary_minus(&line) && n.starts_with('-') {
            line.pop();
            line.push_str(&n[1..]);
        } else {
            line.push_str(n);
        }
        if let Err(problem) = complete(&line).and_then(|s| evaluate(&s)) {
            self.notice = Some(problem);
            return;
        }
        let prev = self.snapshot();
        links::edit(self);
        self.expr = line;
        self.done = false;
        self.changed(prev);
        self.motion.reveal = Some(now());
    }
    pub fn paste(&mut self, parsed: Result<String, Problem>) {
        match parsed {
            Ok(s) => self.insert(&s),
            Err(e) => {
                self.reset_feedback();
                self.notice = Some(e);
            }
        }
    }
    pub fn key(&mut self, k: char) {
        if k != '=' {
            links::edit(self)
        }
        if k == '=' {
            self.save();
            return;
        }
        let prev = self.snapshot();
        self.reset_feedback();
        match self.try_key(k) {
            Ok(()) => self.changed(prev),
            Err(problem) => {
                self.expr = prev.line;
                self.done = prev.done;
                self.notice = Some(problem);
            }
        }
    }

    fn try_key(&mut self, k: char) -> Result<(), Problem> {
        match k {
            'c' => {
                self.expr.clear();
                self.done = false;
                return Ok(());
            }
            'b' => {
                self.expr.pop();
                self.done = false;
                return Ok(());
            }
            _ => (),
        }
        if self.done {
            if k == ')' {
                return Ok(());
            }
            self.expr = if k.is_ascii_digit() || matches!(k, '.' | '(') || self.result().is_err() {
                String::new()
            } else {
                number(self.result()?)
            };
            self.done = false;
        }
        let s = &mut self.expr;
        let last = s
            .rsplit(['+', '-', '*', '/', '(', ')'])
            .next()
            .unwrap_or("");
        let expecting = s.is_empty() || s.ends_with(OPERATORS) || s.ends_with('(');
        match k {
            '0'..='9' | '.' if s.ends_with(['%', ')']) => return Err(Problem::Incomplete),
            '0'..='9' => {
                if let Some((_, dec)) = last.split_once('.') {
                    if dec.len() >= PLACES {
                        return Err(Problem::Precision);
                    }
                } else if last.len() >= INTEGERS {
                    return Err(Problem::Digits);
                }
                if last == "0" {
                    s.pop();
                }
                s.push(k);
            }
            '.' if !last.contains('.') => {
                if last.is_empty() {
                    s.push('0');
                }
                s.push('.');
            }
            '%' if !expecting && !s.ends_with('%') => s.push('%'),
            'n' => toggle_sign(s),
            '(' => {
                if open_groups(s) >= MAX_DEPTH {
                    return Err(Problem::Depth);
                }
                if !expecting {
                    s.push('*');
                }
                s.push('(');
            }
            ')' if !expecting && open_groups(s) > 0 => s.push(')'),
            '+' | '-' | '*' | '/' => {
                if s.is_empty() || s.ends_with('(') {
                    if k == '-' {
                        s.push(k);
                    }
                } else if s.ends_with(OPERATORS) {
                    if unary_minus(s) {
                        s.pop();
                    }
                    if s.is_empty() || s.ends_with('(') {
                        s.push('-');
                    } else {
                        if k != '-' || !s.ends_with(['*', '/']) {
                            s.pop();
                        }
                        s.push(k);
                    }
                } else {
                    s.push(k)
                }
            }
            _ => {}
        }
        if s.len() + open_groups(s) > MAX_EXPR {
            return Err(Problem::Length);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn type_keys(p: &mut Panel, s: &str) {
        for c in s.chars() {
            p.input(c)
        }
    }
    #[test]
    fn entry_and_limits() {
        let mut p = Panel::default();
        type_keys(&mut p, "999999999999999.123456789");
        let prev = p.expr.clone();
        type_keys(&mut p, "0");
        assert_eq!(p.notice, Some(Problem::Precision));
        assert_eq!(p.expr, prev);
        type_keys(&mut p, "c1234567890123456");
        assert_eq!(p.notice, Some(Problem::Digits));
        assert_eq!(p.expr, "123456789012345");
        type_keys(&mut p, "c2*(3+4=");
        assert_eq!(p.value(), "14");
        assert_eq!(p.expr, "2*(3+4)");
        type_keys(&mut p, "+5=");
        assert_eq!(p.value(), "19");
        type_keys(&mut p, "c-(2+3)n*3=");
        assert_eq!(p.value(), "15");
        type_keys(&mut p, "c1/0+");
        assert_eq!(p.result(), Err(Problem::DivideByZero));
        assert!(p.save().is_none());
        type_keys(&mut p, "bb2=");
        assert_eq!(p.value(), "0.5");
    }
    #[test]
    fn undo_redo_and_recall() {
        let mut p = Panel::default();
        type_keys(&mut p, "12+3=");
        p.key('c');
        p.undo(false);
        assert_eq!(p.value(), "15");
        assert!(p.done);
        p.undo(true);
        assert!(p.expr.is_empty());
        p.undo(false);
        p.key('+');
        p.insert("1+3");
        assert_eq!(p.expr, "15+(1+3)");
        p.undo(true);
        assert_eq!(p.value(), "19");
        p.recall(0);
        assert_eq!(p.value(), "15");
        p.undo(false);
        assert_eq!(p.value(), "19");
        for _ in 0..100 {
            type_keys(&mut p, "c1+2=")
        }
        assert_eq!(p.edits.back.len(), STEPS);
        for _ in 0..100 {
            p.undo(false)
        }
        assert_eq!(p.edits.forward.len(), STEPS);
    }
    #[test]
    fn editing_after_error() {
        let mut p = Panel::default();
        type_keys(&mut p, "8+=");
        assert_eq!(p.notice, Some(Problem::Incomplete));
        p.undo(false);
        assert!(!p.done);
        assert_eq!(p.expr, "8+");
        type_keys(&mut p, "2=");
        assert_eq!(p.value(), "10");
        p.undo(false);
        type_keys(&mut p, "b4=");
        assert_eq!(p.value(), "12");
        p.undo(true);
        assert_eq!(p.value(), "12");
    }
    #[test]
    fn paste_is_transactional() {
        let mut p = Panel::default();
        type_keys(&mut p, "2*");
        p.insert("3+4");
        assert_eq!(p.value(), "14");
        p.undo(false);
        p.paste(Err(Problem::Paste));
        assert_eq!(p.expr, "2*");
        p.insert("-2.5");
        assert_eq!(p.value(), "-5");
        type_keys(&mut p, "c10/");
        p.insert("0");
        assert_eq!(p.expr, "10/");
        assert_eq!(p.notice, Some(Problem::DivideByZero));
        type_keys(&mut p, "c200+");
        p.insert("10%");
        assert_eq!(p.value(), "220");
        type_keys(&mut p, "c200-");
        p.insert("(7+3)%");
        assert_eq!(p.value(), "180");
        type_keys(&mut p, "c2*");
        p.insert("(6+1)");
        assert_eq!(p.expr, "2*(6+1)");
        type_keys(&mut p, "c5*-");
        p.insert("-8");
        assert_eq!(p.value(), "40");
    }
}

#[cfg(test)]
#[test]
fn bounded_edit_sequences() {
    let mut p = Panel::default();
    let mut seed = 0x3d28_5b79u32;
    let keys = b"0123456789.+-*/%()bn==b-0123456789c";
    for _ in 0..16000 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        match (seed >> 24) % 47 {
            0 => p.undo(false),
            1 => p.undo(true),
            2 => p.recall((seed % 6) as usize),
            3 => p.insert("-12.5"),
            4 => p.paste(Err(Problem::Paste)),
            _ => p.key(keys[seed as usize % keys.len()] as char),
        }
        assert!(p.expr.len() + open_groups(&p.expr) <= MAX_EXPR);
        assert!(open_groups(&p.expr) <= MAX_DEPTH);
        assert!(p.edits.back.len() + p.edits.forward.len() <= STEPS);
        assert!(p.history.len() <= history::LIMIT);
        if let Ok(n) = p.result() {
            assert_eq!(evaluate(&number(n)), Ok(n));
        }
    }
}
