//! The Calculator's arithmetic, and nothing else (round 41a).
//!
//! # Why this is a module of its own
//!
//! `libra2-ui/src/browse.rs`'s reason, said again: declared at the crate root by
//! `libra2-launcher/src/lib.rs`, the crate's ordinary `cargo test` walks every line below on
//! any machine, with no app built, no panel and no window anywhere. A
//! calculator is the one app on this device whose whole worth is that it is
//! RIGHT, and being right is a property of pure functions, so all of it is
//! pure functions and the binary over it does nothing but draw and dispatch.
//!
//! Nothing here knows what a key looks like, where it is or how it is drawn.
//! [`Key`] is what a press MEANS; `libra2-calculator/src/calcpad.rs` is where each one
//! sits, and the two meet in `libra2-calculator/src/lib.rs`.
//!
//! # The rules this implements, and each is a decision
//!
//! **Precedence, rather than left to right.** `2 + 3 × 4` is 14 here, not 20.
//! A pocket calculator that chains left to right is the cheaper machine, and
//! the reader typing an expression into it has to know it and re-order what
//! they are doing. The pending operations are a stack and an operator folds
//! everything on it that binds at least as tightly, which is one loop.
//!
//! **A fault stands in the display and is cleared by the next press.** There
//! is no key that stops working: a calculator whose keys go dead after a
//! divide by zero is a calculator a reader has to be taught. The press that
//! follows a fault clears the calculation and then does what it says.
//!
//! **Percent is what the operator in front of it makes it.** `50 + 10 %` is
//! 55 because a percentage after a plus is a percentage OF what it is being
//! added to; `50 × 10 %` is 5 because a percentage after a times is a tenth.
//! Both are what every calculator a reader has used does, and the pending
//! operator is the only thing that has to be looked at to tell them apart.
//!
//! **Memory is not part of the calculation.** Clear does not touch it and a
//! fault does not lose it, because a reader puts a number in memory precisely
//! so that clearing the display cannot take it away.

/// The four operations, and how tightly each binds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
}

impl Op {
    /// Which binds first. Two levels, because there are two kinds of
    /// operation here and no third.
    pub fn precedence(self) -> u8 {
        match self {
            Op::Add | Op::Sub => 1,
            Op::Mul | Op::Div => 2,
        }
    }

    /// The mark this operation is drawn with.
    ///
    /// U+00D7 and U+00F7 and not "x" and "/": they are the marks on the keys
    /// of every calculator ever made. Both are declared in
    /// `ui/calculator.slint` so the software renderer bakes their glyphs in,
    /// because a character Rust composes at run time and no .slint literal
    /// carries is drawn as a blank gap. `libra2-files/src/view.rs::MID_DOT` carries
    /// the same note for the same reason.
    ///
    /// AND THE SUBTRACTION MARK IS THE ASCII HYPHEN, WHICH IT WAS NOT MEANT TO
    /// BE. It was U+2212 MINUS SIGN, which is the right character and is in
    /// the cmap of every font this image ships. It reached the character map
    /// the Slint compiler generated for both faces this app draws in, with a
    /// 23x4 bitmap behind it, and it put no ink on the glass at all. Measured
    /// rather than guessed: one probe string of four `A?B` groups, one per
    /// dash, rendered at 48 px in Noto Sans through the preview harness and
    /// read back off the bitmap column by column, inked the hyphen and left
    /// U+2013, U+2212 and U+2014 as blank gaps of their own advance width. This is the second half of the rule
    /// U+25CF taught the About page's serial mask - embedded is not the same
    /// as drawable - and the only evidence that counts is ink on a render.
    ///
    /// The hyphen is what every keyboard, spreadsheet and programming language
    /// on earth subtracts with, so what a reader loses is a slightly higher,
    /// slightly shorter bar than the one beside the times sign.
    pub fn mark(self) -> char {
        match self {
            Op::Add => '+',
            Op::Sub => '-',
            Op::Mul => '\u{d7}',
            Op::Div => '\u{f7}',
        }
    }

    /// Do it, or say why it cannot be done.
    pub fn apply(self, a: f64, b: f64) -> Result<f64, Fault> {
        // BEFORE THE DIVISION AND NOT AFTER IT. `a / 0.0` is an infinity and
        // `0.0 / 0.0` is a NaN, and both would be caught below, but they would
        // be caught as "too large" and "not a number", which is not what
        // happened. The reader divided by zero and the line says so.
        //
        // `b == 0.0` is true of -0.0 as well, which is the right answer: a
        // negative zero divisor is a zero divisor.
        if self == Op::Div && b == 0.0 {
            return Err(Fault::DivideByZero);
        }
        let v = match self {
            Op::Add => a + b,
            Op::Sub => a - b,
            Op::Mul => a * b,
            Op::Div => a / b,
        };
        finite(v)
    }
}

/// What went wrong, in the words the display carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    DivideByZero,
    TooLarge,
    NotANumber,
}

impl Fault {
    /// The line the display shows instead of a number.
    ///
    /// A sentence and not a code. The whole of what a reader can do about any
    /// of these is press something else, and the next press clears it, so the
    /// words say what happened rather than what to do about it.
    pub fn line(self) -> &'static str {
        match self {
            Fault::DivideByZero => "Cannot divide by zero",
            Fault::TooLarge => "Too big to work out",
            Fault::NotANumber => "Not a number",
        }
    }
}

/// A number that came back from arithmetic, or the fault it is instead.
fn finite(v: f64) -> Result<f64, Fault> {
    if v.is_nan() {
        return Err(Fault::NotANumber);
    }
    if !v.is_finite() {
        return Err(Fault::TooLarge);
    }
    Ok(v)
}

/// One press, as the calculator understands it.
///
/// `pad.rs` puts one of these on every key and the loop hands them here. A
/// press is a MEANING and not a character: there is no string anywhere between
/// a finger and this enum for a layout and an engine to disagree across.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Digit(u8),
    Point,
    /// Plus or minus: the sign of what is in the display.
    Sign,
    Op(Op),
    Equals,
    Percent,
    /// Clear: the display first, and the whole calculation on a second press.
    Clear,
    /// One character off the end of what is being typed.
    Back,
    MemClear,
    MemRecall,
    MemStore,
    MemAdd,
}

/// How many significant digits a reader may type.
///
/// NOT AN ARBITRARY CAP. An `f64` carries between 15 and 17 significant
/// decimal digits exactly, and 15 is the number every one of them survives a
/// round trip at. A sixteenth digit would be a digit on the glass that the
/// number behind it does not have, which is the one thing a calculator must
/// never show.
pub const TYPED_DIGITS: usize = 15;

/// How many significant digits a RESULT is shown to.
///
/// Fewer than a reader may type, and deliberately. Two thirds of the way
/// through a long division every `f64` has rubbish in its last two or three
/// digits, and a display that shows them is a display that says
/// `0.100000000000000006` when the answer is a tenth. Twelve is where the
/// rubbish is below the line for the arithmetic four keys can reach.
pub const SHOWN_DIGITS: usize = 12;

/// Beyond these, a number is drawn in exponent form.
///
/// The upper bound is where 15 typed digits stop fitting a plain decimal and
/// the lower is where a plain decimal stops being readable: `0.000000001` is
/// nine zeros and a one, and a tenth of it is a row of zeros nobody can count.
const PLAIN_MAX: f64 = 1e15;
const PLAIN_MIN: f64 = 1e-9;

/// What the reader is typing, as the keys build it.
///
/// A STRUCTURE AND NOT A STRING THAT IS PARSED BACK. Every field here is put
/// there by one key and there is no state a digit, a point or a sign can reach
/// that is not a decimal literal, which is what lets [`Typing::value`] say so
/// out loud rather than guess at a parse failure it cannot have.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Typing {
    neg: bool,
    /// The digits before the point. Never empty: it starts at "0".
    int: String,
    /// The digits after it, once the point has been pressed. `Some("")` is a
    /// point with nothing after it yet, which is `0.` on the glass.
    frac: Option<String>,
}

impl Typing {
    fn from_digit(d: u8) -> Self {
        Typing { neg: false, int: digit_char(d).to_string(), frac: None }
    }

    /// A point pressed with nothing typed: `0.`.
    fn from_point() -> Self {
        Typing { neg: false, int: "0".to_string(), frac: Some(String::new()) }
    }

    /// How many significant digits have been typed.
    ///
    /// A leading zero is not one of them: `0.00007` is one significant digit
    /// and five characters, and counting the characters would stop a reader
    /// typing a small number long before it stopped being exact.
    fn significant(&self) -> usize {
        let int = self.int.trim_start_matches('0');
        let frac = self.frac.as_deref().unwrap_or("");
        if int.is_empty() {
            // Everything before the first non-zero digit of the fraction is a
            // leading zero too.
            frac.trim_start_matches('0').len()
        } else {
            int.len() + frac.len()
        }
    }

    fn digit(&mut self, d: u8) {
        if self.significant() >= TYPED_DIGITS {
            return;
        }
        let c = digit_char(d);
        match &mut self.frac {
            Some(f) => f.push(c),
            None => {
                if self.int == "0" {
                    self.int.clear();
                }
                self.int.push(c);
            }
        }
    }

    fn point(&mut self) {
        // A second point is not a second point. There is one decimal point in
        // a decimal number and pressing the key again is a reader making sure.
        if self.frac.is_none() {
            self.frac = Some(String::new());
        }
    }

    /// Take one character off the end. `false` when there is nothing left,
    /// which is the caller's cue to put the display back to a bare zero.
    fn back(&mut self) -> bool {
        match &mut self.frac {
            Some(f) if !f.is_empty() => {
                f.pop();
                true
            }
            // The point itself.
            Some(_) => {
                self.frac = None;
                true
            }
            None => {
                self.int.pop();
                if self.int.is_empty() {
                    return false;
                }
                true
            }
        }
    }

    /// What it says on the glass, character for character.
    fn text(&self) -> String {
        let mut s = String::new();
        if self.neg {
            s.push('-');
        }
        s.push_str(&self.int);
        if let Some(f) = &self.frac {
            s.push('.');
            s.push_str(f);
        }
        s
    }

    /// What it is worth.
    fn value(&self) -> f64 {
        let mut s = String::new();
        s.push_str(&self.int);
        if let Some(f) = self.frac.as_deref().filter(|f| !f.is_empty()) {
            s.push('.');
            s.push_str(f);
        }
        // EXPECT AND NOT A FALLBACK. Every character in `s` was put there by
        // `digit` or `point`, so it is a run of digits with at most one point
        // in it and at least one digit before it. If that is ever untrue this
        // module has a bug, and a bug in a calculator's parse is the last
        // thing on this device that should be quietly read as zero.
        let v: f64 = s.parse().expect("a run of digits with at most one point in it");
        if self.neg {
            -v
        } else {
            v
        }
    }
}

fn digit_char(d: u8) -> char {
    // The pad hands 0 to 9 and there is no eleventh key. A value outside it is
    // this crate disagreeing with itself.
    assert!(d <= 9, "a digit key is 0 to 9, not {d}");
    (b'0' + d) as char
}

/// One number or one mark of the line above the display.
///
/// A TOKEN AND NOT A STRING, because the line is drawn from it: the numbers
/// are set in the body serif and the marks are the operation's own character,
/// and a view handed a finished sentence could not tell them apart. It is also
/// what makes the line testable as a list rather than as a rendering.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Token {
    Number(String),
    Mark(char),
}

/// The calculator.
#[derive(Clone, PartialEq, Debug)]
pub struct Calc {
    /// What is being typed, or nothing when the display holds a value.
    typing: Option<Typing>,
    /// What the display holds when nothing is being typed.
    value: f64,
    /// The operations waiting on a left operand, innermost last.
    pending: Vec<(f64, Op)>,
    /// What is in memory, or nothing when memory has never been set.
    memory: Option<f64>,
    fault: Option<Fault>,
    /// The last press was an operator and nothing has been typed since, so
    /// the next operator REPLACES it rather than stacking on it.
    fresh_op: bool,
    /// The display holds the answer to an `=`.
    done: bool,
}

impl Default for Calc {
    fn default() -> Self {
        Calc {
            typing: None,
            value: 0.0,
            pending: Vec::new(),
            memory: None,
            fault: None,
            fresh_op: false,
            done: false,
        }
    }
}

impl Calc {
    pub fn new() -> Self {
        Self::default()
    }

    // --- what the display says ---------------------------------------------

    /// The big line: what is being typed, the value standing there, or the
    /// fault's own sentence.
    pub fn display(&self) -> String {
        if let Some(f) = self.fault {
            return f.line().to_string();
        }
        match &self.typing {
            Some(t) => t.text(),
            None => format_number(self.value),
        }
    }

    /// Whether the big line is a fault rather than a number, so the view can
    /// set it at the size a sentence needs rather than at a number's.
    pub fn is_fault(&self) -> bool {
        self.fault.is_some()
    }

    /// The line above it: every operation still waiting, in order.
    ///
    /// It ends on a mark, always, because the number the mark is waiting for
    /// is the one in the display underneath. A finished calculation has no
    /// pending operation and therefore no line at all, which is what makes an
    /// answer look like an answer.
    pub fn tokens(&self) -> Vec<Token> {
        let mut out = Vec::with_capacity(self.pending.len() * 2);
        for (left, op) in &self.pending {
            out.push(Token::Number(format_number(*left)));
            out.push(Token::Mark(op.mark()));
        }
        out
    }

    /// The same line, joined for a view that draws one string.
    pub fn expression(&self) -> String {
        let mut s = String::new();
        for t in self.tokens() {
            if !s.is_empty() {
                s.push(' ');
            }
            match t {
                Token::Number(n) => s.push_str(&n),
                Token::Mark(m) => s.push(m),
            }
        }
        s
    }

    /// What is in memory, or nothing.
    pub fn memory(&self) -> Option<f64> {
        self.memory
    }

    /// What the memory line says, or nothing when memory has never been set.
    pub fn memory_line(&self) -> Option<String> {
        self.memory.map(|m| format!("{MEMORY_MARK} {}", format_number(m)))
    }

    /// The number the display is worth right now.
    fn shown(&self) -> f64 {
        match &self.typing {
            Some(t) => t.value(),
            None => self.value,
        }
    }

    // --- the press ---------------------------------------------------------

    /// One key.
    pub fn press(&mut self, key: Key) {
        // A FAULT IS CLEARED BY WHATEVER COMES NEXT, and then that key acts.
        // Memory survives it: it is not part of the calculation that failed.
        if self.fault.is_some() {
            let memory = self.memory;
            *self = Calc::new();
            self.memory = memory;
        }
        match key {
            Key::Digit(d) => self.digit(d),
            Key::Point => self.point(),
            Key::Sign => self.sign(),
            Key::Back => self.back(),
            Key::Clear => self.clear(),
            Key::Op(op) => self.operator(op),
            Key::Equals => self.equals(),
            Key::Percent => self.percent(),
            Key::MemClear => self.memory = None,
            Key::MemRecall => self.recall(),
            Key::MemStore => self.memory = Some(self.shown()),
            Key::MemAdd => self.mem_add(),
        }
    }

    fn digit(&mut self, d: u8) {
        self.fresh_op = false;
        match &mut self.typing {
            Some(t) => t.digit(d),
            None => {
                // A digit after an answer starts a new calculation rather
                // than appending to the answer, which is what every
                // calculator does and what a reader expects.
                self.typing = Some(Typing::from_digit(d));
                self.done = false;
            }
        }
    }

    fn point(&mut self) {
        self.fresh_op = false;
        match &mut self.typing {
            Some(t) => t.point(),
            None => {
                self.typing = Some(Typing::from_point());
                self.done = false;
            }
        }
    }

    fn sign(&mut self) {
        self.fresh_op = false;
        match &mut self.typing {
            Some(t) => t.neg = !t.neg,
            // A standing value is negated where it is, so the sign key works
            // on an answer as well as on something half typed.
            None => self.value = -self.value,
        }
    }

    fn back(&mut self) {
        self.fresh_op = false;
        match &mut self.typing {
            Some(t) => {
                if !t.back() {
                    self.typing = None;
                    self.value = 0.0;
                }
            }
            // Backspace on a standing value clears the display and leaves the
            // pending operations alone. There is nothing to take a character
            // off - the number came out of an operation and not off the keys -
            // and doing nothing at all would be the one dead press on the pad.
            None => {
                self.value = 0.0;
                self.done = false;
            }
        }
    }

    fn clear(&mut self) {
        self.fresh_op = false;
        // TWO STAGES IN ONE KEY, which is what a pad with room for one clear
        // key has to do. The first press takes back the number: the reader
        // mistyped and the calculation in front of it is still theirs. A
        // second press, with the display already at a bare zero, takes the
        // calculation as well.
        if self.typing.is_some() || self.value != 0.0 || self.done {
            self.typing = None;
            self.value = 0.0;
            self.done = false;
        } else {
            self.pending.clear();
        }
    }

    fn operator(&mut self, op: Op) {
        // An operator straight after an operator REPLACES it. The reader
        // changed their mind about which one; they did not ask for two.
        if self.fresh_op {
            if let Some(last) = self.pending.last_mut() {
                last.1 = op;
                return;
            }
        }
        let mut acc = self.shown();
        // Fold everything on the stack that binds at least as tightly as the
        // operator just pressed, which is the whole of the precedence rule.
        while let Some(&(left, top)) = self.pending.last() {
            if top.precedence() < op.precedence() {
                break;
            }
            self.pending.pop();
            match top.apply(left, acc) {
                Ok(v) => acc = v,
                Err(f) => return self.fail(f),
            }
        }
        self.pending.push((acc, op));
        self.typing = None;
        self.value = acc;
        self.done = false;
        self.fresh_op = true;
    }

    fn equals(&mut self) {
        let mut acc = self.shown();
        while let Some((left, op)) = self.pending.pop() {
            match op.apply(left, acc) {
                Ok(v) => acc = v,
                Err(f) => return self.fail(f),
            }
        }
        self.typing = None;
        self.value = acc;
        self.done = true;
        self.fresh_op = false;
    }

    fn percent(&mut self) {
        self.fresh_op = false;
        let v = self.shown();
        let out = match self.pending.last() {
            // A percentage OF the number it is being added to or taken from,
            // which is what `50 + 10 %` means to everybody who types it.
            Some(&(left, Op::Add)) | Some(&(left, Op::Sub)) => left * v / 100.0,
            // And a plain hundredth everywhere else, including with nothing
            // pending at all.
            _ => v / 100.0,
        };
        match finite(out) {
            Ok(v) => self.set_shown(v),
            Err(f) => self.fail(f),
        }
    }

    fn recall(&mut self) {
        self.fresh_op = false;
        // An empty memory recalls a zero, because that is what an empty
        // memory holds. It is not a refusal and there is nothing to refuse.
        self.set_shown(self.memory.unwrap_or(0.0));
    }

    fn mem_add(&mut self) {
        match finite(self.memory.unwrap_or(0.0) + self.shown()) {
            Ok(v) => self.memory = Some(v),
            Err(f) => self.fail(f),
        }
    }

    /// Put a number in the display without touching what is pending.
    fn set_shown(&mut self, v: f64) {
        self.typing = None;
        self.value = v;
        self.done = false;
    }

    /// The calculation is over and the display says why.
    ///
    /// Everything goes but the memory: a reader who put a number away before
    /// dividing by zero has not lost it.
    fn fail(&mut self, f: Fault) {
        self.typing = None;
        self.value = 0.0;
        self.pending.clear();
        self.fresh_op = false;
        self.done = false;
        self.fault = Some(f);
    }
}

/// The mark that says there is something in memory.
///
/// One capital M, which is what the memory light on a desk calculator is. It
/// is declared in `ui/calculator.slint` with the rest of the display's
/// characters so its glyph is baked in.
pub const MEMORY_MARK: &str = "M";

/// A number, as this display writes it.
///
/// THE ONE PLACE A NUMBER BECOMES CHARACTERS. The display, the line above it,
/// the memory line and every test below go through here, so there is no second
/// rounding rule anywhere for two lines of the same screen to disagree across.
pub fn format_number(v: f64) -> String {
    // -0.0 is a zero. It comes out of `0 × -1` and out of the sign key, and
    // "-0" on a display is a number a reader would have to be told about.
    if v == 0.0 {
        return "0".to_string();
    }
    if !v.is_finite() {
        // Nothing in this module hands an infinity here - every path checks
        // through `finite` first - so this is a bug rather than a value, and
        // it says so on the glass rather than drawing "inf".
        return Fault::TooLarge.line().to_string();
    }
    let a = v.abs();
    if !(PLAIN_MIN..PLAIN_MAX).contains(&a) {
        return exponent_form(v);
    }
    plain(v)
}

/// A number in plain decimal, rounded to [`SHOWN_DIGITS`] significant ones.
///
/// A whole number with more digits than that in front of the point keeps all
/// of them: rounding 123456789012345 to twelve would put a number on the glass
/// that is not the answer, and there is no room after the point to give the
/// rounding back. The clamp at zero places is what says so.
fn plain(v: f64) -> String {
    let exp = v.abs().log10().floor() as i32;
    // Places AFTER the point that leave SHOWN_DIGITS significant ones. A
    // number with more digits before the point than that asks for none.
    let places = (SHOWN_DIGITS as i32 - 1 - exp).clamp(0, 17) as usize;
    let mut s = format!("{v:.places$}");
    trim(&mut s);
    // A number smaller than the last place rounds to zero, and a rounded-away
    // negative is still a zero.
    if s == "-0" {
        s = "0".to_string();
    }
    s
}

/// A number too big or too small for a plain decimal.
fn exponent_form(v: f64) -> String {
    let s = format!("{:.*e}", SHOWN_DIGITS - 1, v);
    let (mantissa, exp) = s.split_once('e').expect("{:e} always writes an e");
    let mut m = mantissa.to_string();
    trim(&mut m);
    format!("{m}e{exp}")
}

/// Take the trailing zeros, and then the point, off a fixed-place decimal.
fn trim(s: &mut String) {
    if !s.contains('.') {
        return;
    }
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Type a whole calculation, one character at a time.
    ///
    /// The characters are the marks on the keys, so a test reads as the thing
    /// a thumb did. Anything this cannot spell is pressed with `Key` directly.
    fn run(script: &str) -> Calc {
        let mut c = Calc::new();
        for ch in script.chars() {
            let key = match ch {
                '0'..='9' => Key::Digit(ch as u8 - b'0'),
                '.' => Key::Point,
                '+' => Key::Op(Op::Add),
                '-' => Key::Op(Op::Sub),
                '*' => Key::Op(Op::Mul),
                '/' => Key::Op(Op::Div),
                '=' => Key::Equals,
                '%' => Key::Percent,
                'C' => Key::Clear,
                '<' => Key::Back,
                '~' => Key::Sign,
                ' ' => continue,
                _ => panic!("no key spells {ch:?}"),
            };
            c.press(key);
        }
        c
    }

    fn shows(script: &str) -> String {
        run(script).display()
    }

    // --- the four operations -------------------------------------------------

    #[test]
    fn the_four_operations() {
        assert_eq!(shows("2+3="), "5");
        assert_eq!(shows("9-4="), "5");
        assert_eq!(shows("6*7="), "42");
        assert_eq!(shows("84/2="), "42");
    }

    #[test]
    fn precedence_binds_before_the_equals() {
        // The whole reason the pending operations are a stack.
        assert_eq!(shows("2+3*4="), "14");
        assert_eq!(shows("2*3+4="), "10");
        assert_eq!(shows("2+3*4-5="), "9");
        assert_eq!(shows("100-2*3="), "94");
        assert_eq!(shows("2+3*4*5="), "62");
        assert_eq!(shows("1+2+3+4="), "10");
        assert_eq!(shows("2*3*4="), "24");
    }

    #[test]
    fn division_folds_at_the_same_level_as_multiplication() {
        // Left to right within a level: 8 / 4 * 2 is 4 and never 1.
        assert_eq!(shows("8/4*2="), "4");
        assert_eq!(shows("8*4/2="), "16");
        assert_eq!(shows("1+8/4="), "3");
    }

    #[test]
    fn subtraction_folds_left_to_right() {
        assert_eq!(shows("10-3-2="), "5");
        assert_eq!(shows("10-3+2="), "9");
    }

    #[test]
    fn an_operator_shows_the_running_total_as_it_goes() {
        // What the display holds between the operator and the next number is
        // everything that has been folded so far, which is what makes a long
        // sum readable while it is being typed.
        assert_eq!(shows("2+3*4-"), "14");
        assert_eq!(shows("2+3*"), "3", "a times folds nothing, so the 3 stands");
        assert_eq!(shows("2+3+"), "5");
    }

    #[test]
    fn an_operator_after_an_operator_replaces_it() {
        assert_eq!(shows("6+*2="), "12");
        assert_eq!(shows("6+-*/2="), "3");
        // And typing after the swap makes it an ordinary operator again.
        assert_eq!(shows("6+2*3="), "12");
    }

    #[test]
    fn equals_with_a_dangling_operator_uses_the_display_twice() {
        assert_eq!(shows("5+="), "10");
        assert_eq!(shows("5*="), "25");
    }

    #[test]
    fn equals_on_a_bare_number_is_that_number() {
        assert_eq!(shows("42="), "42");
        assert_eq!(shows("="), "0");
    }

    #[test]
    fn a_digit_after_an_answer_starts_again() {
        let c = run("2+3=7");
        assert_eq!(c.display(), "7");
        assert_eq!(c.expression(), "");
        assert_eq!(run("2+3=7+1=").display(), "8");
    }

    #[test]
    fn an_operator_after_an_answer_carries_it_on() {
        assert_eq!(shows("2+3=*2="), "10");
    }

    // --- typing ---------------------------------------------------------------

    #[test]
    fn digits_build_a_number() {
        assert_eq!(shows("0"), "0");
        assert_eq!(shows("00"), "0");
        assert_eq!(shows("007"), "7");
        assert_eq!(shows("1234567890"), "1234567890");
    }

    #[test]
    fn the_point_and_what_follows_it() {
        assert_eq!(shows("."), "0.");
        assert_eq!(shows("0."), "0.");
        assert_eq!(shows(".5"), "0.5");
        assert_eq!(shows("1.50"), "1.50", "typed zeros stay while they are being typed");
        assert_eq!(shows("1.2.3"), "1.23", "the second point is not a second point");
        assert_eq!(shows("1.50="), "1.5", "and go when the number becomes a value");
    }

    #[test]
    fn the_sign_key_turns_what_is_in_the_display() {
        assert_eq!(shows("5~"), "-5");
        assert_eq!(shows("5~~"), "5");
        // Pressed with nothing typed it turns the zero that is standing there,
        // which is a zero either way; the 5 that follows starts a fresh
        // number. That is what a desk calculator does and it is why the key is
        // used after a number rather than before one.
        assert_eq!(shows("~5"), "5");
        assert_eq!(shows("2+3=~"), "-5", "and it turns a standing answer");
        assert_eq!(shows("5~+3="), "-2");
    }

    #[test]
    fn backspace_takes_one_character_at_a_time() {
        assert_eq!(shows("123<"), "12");
        assert_eq!(shows("123<<"), "1");
        assert_eq!(shows("123<<<"), "0", "and the last one leaves a bare zero");
        assert_eq!(shows("123<<<<"), "0");
        assert_eq!(shows("1.5<"), "1.", "the digit after the point");
        assert_eq!(shows("1.5<<"), "1", "then the point itself");
        assert_eq!(shows("1.5<<<"), "0");
    }

    #[test]
    fn backspace_on_an_answer_clears_the_display_and_keeps_the_calculation() {
        let c = run("2+3=<");
        assert_eq!(c.display(), "0");
        let c = run("2+3*<");
        assert_eq!(c.display(), "0");
        assert_eq!(c.expression(), "2 + 3 \u{d7}");
    }

    #[test]
    fn a_reader_cannot_type_more_digits_than_the_number_can_hold() {
        // Sixteen ones, and the sixteenth does not land: an f64 does not have
        // it, so the glass must not show it.
        assert_eq!(shows("1111111111111111"), "111111111111111");
        assert_eq!(shows("1111111111111111").len(), TYPED_DIGITS);
        // Leading zeros are not significant, so a small number is not cut
        // short by the zeros in front of it.
        assert_eq!(shows("0.000000000000000001"), "0.000000000000000001");
    }

    // --- clear ---------------------------------------------------------------

    #[test]
    fn clear_takes_the_number_first_and_the_calculation_second() {
        let c = run("2+3C");
        assert_eq!(c.display(), "0");
        assert_eq!(c.expression(), "2 +", "the sum in front is still the reader's");
        let c = run("2+3CC");
        assert_eq!(c.display(), "0");
        assert_eq!(c.expression(), "", "and a second press takes it too");
        // A cleared calculation carries on from nothing.
        assert_eq!(shows("2+3CC7+1="), "8");
    }

    #[test]
    fn clear_on_an_answer_clears_the_answer() {
        let c = run("2+3=C");
        assert_eq!(c.display(), "0");
        assert_eq!(c.expression(), "");
    }

    // --- percent -------------------------------------------------------------

    #[test]
    fn percent_after_a_plus_or_a_minus_is_a_percentage_of_what_it_joins() {
        assert_eq!(shows("50+10%="), "55");
        assert_eq!(shows("50-10%="), "45");
        assert_eq!(shows("200+25%="), "250");
    }

    #[test]
    fn percent_anywhere_else_is_a_hundredth() {
        assert_eq!(shows("50*10%="), "5");
        assert_eq!(shows("50/10%="), "500");
        assert_eq!(shows("10%"), "0.1");
        assert_eq!(shows("10%="), "0.1");
    }

    #[test]
    fn percent_reads_the_operator_it_is_actually_under() {
        // The plus has been folded away by the times, so this percent is a
        // hundredth of 4 and not a percentage of 2.
        assert_eq!(shows("2+3*4%"), "0.04");
    }

    // --- memory ---------------------------------------------------------------

    #[test]
    fn memory_stores_recalls_adds_and_clears() {
        let mut c = Calc::new();
        assert_eq!(c.memory(), None);
        assert_eq!(c.memory_line(), None);

        for k in [Key::Digit(4), Key::Digit(2), Key::MemStore] {
            c.press(k);
        }
        assert_eq!(c.memory(), Some(42.0));
        assert_eq!(c.memory_line().as_deref(), Some("M 42"));

        c.press(Key::Clear);
        c.press(Key::Clear);
        assert_eq!(c.display(), "0");
        c.press(Key::MemRecall);
        assert_eq!(c.display(), "42");

        c.press(Key::MemAdd);
        assert_eq!(c.memory(), Some(84.0));

        c.press(Key::MemClear);
        assert_eq!(c.memory(), None);
        assert_eq!(c.memory_line(), None);
    }

    #[test]
    fn recalling_an_empty_memory_is_a_zero_and_not_a_refusal() {
        let mut c = Calc::new();
        c.press(Key::Digit(9));
        c.press(Key::MemRecall);
        assert_eq!(c.display(), "0");
    }

    #[test]
    fn a_recalled_number_is_an_operand_like_any_other() {
        let mut c = Calc::new();
        for k in [Key::Digit(7), Key::MemStore, Key::Clear, Key::Clear] {
            c.press(k);
        }
        for k in [Key::Digit(3), Key::Op(Op::Mul), Key::MemRecall, Key::Equals] {
            c.press(k);
        }
        assert_eq!(c.display(), "21");
    }

    #[test]
    fn memory_survives_a_clear_and_a_fault() {
        let mut c = Calc::new();
        for k in [Key::Digit(5), Key::MemStore] {
            c.press(k);
        }
        c.press(Key::Clear);
        c.press(Key::Clear);
        assert_eq!(c.memory(), Some(5.0));
        for k in [Key::Digit(1), Key::Op(Op::Div), Key::Digit(0), Key::Equals] {
            c.press(k);
        }
        assert!(c.is_fault());
        assert_eq!(c.memory(), Some(5.0));
        c.press(Key::MemRecall);
        assert_eq!(c.display(), "5");
    }

    #[test]
    fn a_memory_that_overflows_is_a_fault_and_not_an_infinity() {
        let mut c = Calc::new();
        // A number this big cannot be typed on a pad with fifteen digits in
        // it, so it is put in place rather than pressed: what is under test is
        // the addition and not the typing.
        c.memory = Some(f64::MAX);
        c.value = f64::MAX;
        c.press(Key::MemAdd);
        assert!(c.is_fault());
        assert_eq!(c.display(), Fault::TooLarge.line());
    }

    // --- the faults -----------------------------------------------------------

    #[test]
    fn dividing_by_zero_says_so() {
        let c = run("1/0=");
        assert!(c.is_fault());
        assert_eq!(c.display(), "Cannot divide by zero");
        assert_eq!(c.expression(), "");
        // Every shape of zero: typed, negative, and the empty display.
        assert_eq!(shows("1/0.="), "Cannot divide by zero");
        assert_eq!(shows("1/0~="), "Cannot divide by zero");
        assert_eq!(shows("0/0="), "Cannot divide by zero");
        // And NOT the dangling operator, which divides the display by itself:
        // "1 / =" is one over one, exactly as "5 + =" is five plus five.
        assert_eq!(shows("1/="), "1");
    }

    #[test]
    fn dividing_by_zero_inside_a_sum_stops_the_sum() {
        assert_eq!(shows("1+2/0="), "Cannot divide by zero");
        // And on the operator that folds it, not only on the equals.
        assert_eq!(shows("2/0+"), "Cannot divide by zero");
    }

    #[test]
    fn a_number_too_big_to_hold_says_so() {
        let mut c = Calc::new();
        c.value = 1e308;
        c.press(Key::Op(Op::Mul));
        c.value = 1e308;
        c.press(Key::Equals);
        assert!(c.is_fault());
        assert_eq!(c.display(), "Too big to work out");
    }

    #[test]
    fn the_press_after_a_fault_clears_it_and_then_acts() {
        assert_eq!(shows("1/0=7"), "7");
        assert_eq!(shows("1/0=C"), "0");
        assert_eq!(shows("1/0=7+1="), "8");
        // Even an operator, which then has a zero to work on.
        assert_eq!(shows("1/0=+5="), "5");
    }

    #[test]
    fn apply_names_the_fault_rather_than_returning_an_infinity() {
        assert_eq!(Op::Div.apply(1.0, 0.0), Err(Fault::DivideByZero));
        assert_eq!(Op::Div.apply(0.0, -0.0), Err(Fault::DivideByZero));
        assert_eq!(Op::Mul.apply(f64::MAX, 2.0), Err(Fault::TooLarge));
        assert_eq!(Op::Add.apply(f64::MAX, f64::MAX), Err(Fault::TooLarge));
        assert_eq!(Op::Sub.apply(-f64::MAX, f64::MAX), Err(Fault::TooLarge));
        assert_eq!(Op::Add.apply(2.0, 3.0), Ok(5.0));
    }

    #[test]
    fn every_fault_has_its_own_sentence_and_no_two_are_the_same() {
        let all = [Fault::DivideByZero, Fault::TooLarge, Fault::NotANumber];
        for (i, a) in all.iter().enumerate() {
            assert!(!a.line().is_empty());
            // Sentences, in the house's own case: one capital at the front.
            assert!(a.line().starts_with(|c: char| c.is_uppercase()));
            for b in &all[i + 1..] {
                assert_ne!(a.line(), b.line());
            }
        }
    }

    // --- the marks ------------------------------------------------------------

    #[test]
    fn each_operation_has_its_own_mark() {
        assert_eq!(Op::Add.mark(), '+');
        assert_eq!(Op::Sub.mark(), '-');
        assert_eq!(Op::Mul.mark(), '\u{d7}');
        assert_eq!(Op::Div.mark(), '\u{f7}');
        for (a, b) in [(Op::Add, Op::Sub), (Op::Mul, Op::Div), (Op::Add, Op::Mul)] {
            assert_ne!(a.mark(), b.mark());
        }
    }

    /// EVERY MARK THIS APP CAN DRAW IS ONE THAT PUTS INK ON THE GLASS.
    ///
    /// The set is a measurement and not a font's cmap: `Op::mark`'s own note
    /// says how it was taken and what it cost to find out. U+2212 MINUS SIGN
    /// is in every font this image ships, reaches the generated character map
    /// with a bitmap behind it, and draws nothing; so do U+2013 and U+2014.
    /// This is the guard that stops the right character being put back.
    #[test]
    fn every_mark_is_a_character_this_renderer_actually_inks() {
        const DRAWS: &str = "0123456789.-+\u{d7}\u{f7}=%\u{b1}e";
        const DOES_NOT_DRAW: [char; 3] = ['\u{2212}', '\u{2013}', '\u{2014}'];
        for op in [Op::Add, Op::Sub, Op::Mul, Op::Div] {
            assert!(DRAWS.contains(op.mark()), "{:?} draws {:?}", op, op.mark());
            assert!(!DOES_NOT_DRAW.contains(&op.mark()), "{:?} draws a blank gap", op);
        }
        // And every character a number can be made of, for the same reason.
        for probe in [0.0, -1.5, 1e20, 1e-20, 1.0 / 3.0] {
            for ch in format_number(probe).chars() {
                assert!(DRAWS.contains(ch), "{probe} draws {ch:?}, which this renderer does not");
            }
        }
    }

    #[test]
    fn precedence_is_two_levels_and_the_right_way_round() {
        assert!(Op::Mul.precedence() > Op::Add.precedence());
        assert_eq!(Op::Mul.precedence(), Op::Div.precedence());
        assert_eq!(Op::Add.precedence(), Op::Sub.precedence());
    }

    // --- the line above the display -------------------------------------------

    #[test]
    fn the_tokens_are_the_operations_still_waiting() {
        let c = run("2+3*");
        assert_eq!(
            c.tokens(),
            vec![
                Token::Number("2".into()),
                Token::Mark('+'),
                Token::Number("3".into()),
                Token::Mark('\u{d7}'),
            ]
        );
        assert_eq!(c.expression(), "2 + 3 \u{d7}");
    }

    #[test]
    fn the_line_is_empty_when_nothing_is_waiting() {
        assert_eq!(run("").tokens(), vec![]);
        assert_eq!(run("42").tokens(), vec![]);
        assert_eq!(run("2+3=").tokens(), vec![], "an answer waits for nothing");
        assert_eq!(run("1/0=").tokens(), vec![], "and neither does a fault");
    }

    #[test]
    fn the_line_shrinks_as_the_operations_fold() {
        // The times folds into the plus's left operand the moment a plus
        // arrives, so the line goes from two operations to one.
        let c = run("2+3*4");
        assert_eq!(c.expression(), "2 + 3 \u{d7}");
        let c = run("2+3*4+");
        assert_eq!(c.expression(), "14 +");
    }

    #[test]
    fn the_line_always_ends_on_a_mark() {
        for script in ["2+", "2+3*", "2+3*4-", "1-2-3-4-", "9/"] {
            let t = run(script).tokens();
            assert!(matches!(t.last(), Some(Token::Mark(_))), "{script} ended on a number");
            // And alternates, number then mark, all the way down.
            for (i, tok) in t.iter().enumerate() {
                let want_number = i % 2 == 0;
                assert_eq!(want_number, matches!(tok, Token::Number(_)), "{script} token {i}");
            }
        }
    }

    // --- the numbers on the glass ---------------------------------------------

    #[test]
    fn whole_numbers_have_no_point() {
        assert_eq!(format_number(0.0), "0");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(1.0), "1");
        assert_eq!(format_number(-42.0), "-42");
        assert_eq!(format_number(1_000_000.0), "1000000");
    }

    #[test]
    fn fractions_are_shown_to_twelve_significant_digits() {
        assert_eq!(format_number(0.5), "0.5");
        assert_eq!(format_number(1.0 / 3.0), "0.333333333333");
        assert_eq!(format_number(2.0 / 3.0), "0.666666666667");
        assert_eq!(format_number(123.456), "123.456");
        // The one every calculator is judged on: a tenth plus two tenths.
        assert_eq!(format_number(0.1 + 0.2), "0.3");
        assert_eq!(shows("0.1+0.2="), "0.3");
    }

    #[test]
    fn very_large_and_very_small_numbers_take_an_exponent() {
        assert_eq!(format_number(1e15), "1e15");
        assert_eq!(format_number(1.5e20), "1.5e20");
        assert_eq!(format_number(-2e-12), "-2e-12");
        assert_eq!(format_number(1e-9), "0.000000001", "the last plain one");
        assert_eq!(format_number(1e-10), "1e-10", "and the first that is not");
        assert_eq!(format_number(999_999_999_999_999.0), "999999999999999");
    }

    #[test]
    fn a_number_rounded_away_is_a_zero_and_not_a_negative_zero() {
        // Below the last plain place it is an exponent rather than a row of
        // zeros, and the rounding-away case is `plain` on its own.
        assert_eq!(format_number(-1e-13), "-1e-13");
        assert_eq!(plain(-1e-30), "0");
        assert_eq!(plain(1e-30), "0");
    }

    #[test]
    fn every_number_this_display_writes_is_made_of_characters_the_font_has() {
        // The software renderer bakes in the glyphs it can see in a .slint
        // literal, so a display that could compose a character no literal
        // carries would draw a blank gap on the glass. This is the set, and
        // ui/calculator.slint declares exactly it.
        let allowed = "0123456789.-e";
        let probes = [
            0.0, 1.0, -1.0, 0.5, -0.5, 1e15, -1e15, 1e-9, 1e-10, -1e-10, 1.0 / 3.0,
            f64::MAX, f64::MIN, f64::MIN_POSITIVE, 123.456, -999.999,
        ];
        for p in probes {
            for ch in format_number(p).chars() {
                assert!(allowed.contains(ch), "{p} draws {ch:?}, which is not in {allowed:?}");
            }
        }
    }

    #[test]
    fn a_typed_number_is_made_of_the_same_characters() {
        let allowed = "0123456789.-";
        let c = run("~123.456");
        for ch in c.display().chars() {
            assert!(allowed.contains(ch), "{ch:?} is not a character the keys can make");
        }
    }

    // --- the whole machine ----------------------------------------------------

    #[test]
    fn a_long_sitting_ends_where_it_should() {
        // A reader working out a shopping bill: three items, a discount and
        // the memory used the way a memory is used.
        let mut c = Calc::new();
        for k in "12.50+8.99+3.25=".chars() {
            c.press(match k {
                '0'..='9' => Key::Digit(k as u8 - b'0'),
                '.' => Key::Point,
                '+' => Key::Op(Op::Add),
                '=' => Key::Equals,
                _ => unreachable!(),
            });
        }
        assert_eq!(c.display(), "24.74");
        c.press(Key::MemStore);
        for k in [Key::Digit(1), Key::Digit(0), Key::Percent] {
            c.press(k);
        }
        assert_eq!(c.display(), "0.1", "a percent with nothing pending is a hundredth");
        c.press(Key::MemRecall);
        assert_eq!(c.display(), "24.74");
        for k in [Key::Op(Op::Sub), Key::Digit(1), Key::Digit(0), Key::Percent, Key::Equals] {
            c.press(k);
        }
        assert_eq!(c.display(), "22.266");
    }

    #[test]
    fn no_sequence_of_presses_leaves_the_engine_unable_to_answer() {
        // EVERY KEY AFTER EVERY KEY, twice over. There is no press that panics
        // and none that leaves the display with nothing in it, which is the
        // one property a hit test cannot check and a reader would find in a
        // minute.
        let keys = [
            Key::Digit(0),
            Key::Digit(7),
            Key::Point,
            Key::Sign,
            Key::Op(Op::Add),
            Key::Op(Op::Sub),
            Key::Op(Op::Mul),
            Key::Op(Op::Div),
            Key::Equals,
            Key::Percent,
            Key::Clear,
            Key::Back,
            Key::MemClear,
            Key::MemRecall,
            Key::MemStore,
            Key::MemAdd,
        ];
        for a in keys {
            for b in keys {
                for c3 in keys {
                    let mut c = Calc::new();
                    c.press(a);
                    c.press(b);
                    c.press(c3);
                    let shown = c.display();
                    assert!(!shown.is_empty(), "{a:?} {b:?} {c3:?} showed nothing");
                    assert!(!shown.contains("NaN"), "{a:?} {b:?} {c3:?} showed {shown}");
                    assert!(!shown.contains("inf"), "{a:?} {b:?} {c3:?} showed {shown}");
                    // And the line above it is well formed whatever happened.
                    let t = c.tokens();
                    assert_eq!(t.len() % 2, 0, "{a:?} {b:?} {c3:?} left a half token");
                }
            }
        }
    }
}
