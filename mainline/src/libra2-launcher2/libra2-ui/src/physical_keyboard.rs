//! Linux evdev keyboards, including HID and the stock reMarkable pogo driver.
//! Each keyboard owns its held keys. A disconnect or SYN_DROPPED cannot leave
//! Slint with a stuck modifier. Key repeat is accepted only after a real press.
use std::collections::{BTreeMap, BTreeSet};
use slint::platform::{Key, WindowEvent};
use crate::input::KeyboardEvent;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout { #[default] Us, Uk }

#[derive(Default)]
struct Device { held: BTreeSet<u16>, caps: bool }

#[derive(Default)]
pub struct Keyboard { devices: BTreeMap<String, Device>, pub layout: Layout }

#[derive(Debug, PartialEq, Eq)]
pub struct Stroke { pub text: String, pub shift: bool, pub control: bool, pub alt: bool, pub meta: bool }

impl Stroke {
    pub fn dispatch(&self, window: &slint::Window) {
        let modifiers = [(self.shift, Key::Shift), (self.control, Key::Control),
            (self.alt, Key::Alt), (self.meta, Key::Meta)];
        for (held, key) in modifiers {
            if held { window.dispatch_event(WindowEvent::KeyPressed { text: char::from(key).to_string().into() }); }
        }
        window.dispatch_event(WindowEvent::KeyPressed { text: self.text.as_str().into() });
        window.dispatch_event(WindowEvent::KeyReleased { text: self.text.as_str().into() });
        for (held, key) in modifiers.into_iter().rev() {
            if held { window.dispatch_event(WindowEvent::KeyReleased { text: char::from(key).to_string().into() }); }
        }
    }
}

impl Keyboard {
    pub fn reset(&mut self) { self.devices.clear(); }

    pub fn feed(&mut self, event: KeyboardEvent) -> Option<Stroke> {
        let (device, code, value) = match event {
            KeyboardEvent::Reset { device } => { self.devices.remove(&device); return None; }
            KeyboardEvent::Key { device, code, value } => (device, code, value),
        };
        let d = self.devices.entry(device).or_default();
        match value {
            0 => { d.held.remove(&code); return None; }
            1 => { if !d.held.insert(code) { return None; } }
            2 if d.held.contains(&code) => {}
            _ => return None,
        }
        if code == 58 { if value == 1 { d.caps = !d.caps; } return None; }
        if [29, 42, 54, 56, 97, 100, 125, 126].contains(&code) { return None; }
        let shift = d.held.contains(&42) || d.held.contains(&54);
        let control = d.held.contains(&29) || d.held.contains(&97);
        let alt = d.held.contains(&56);
        let meta = d.held.contains(&125) || d.held.contains(&126);
        // UK AltGr+4 is the euro sign. Other unsupported AltGr combinations
        // must not silently insert the wrong character.
        let text = if d.held.contains(&100) {
            if self.layout == Layout::Uk && code == 5 { "€".into() } else { return None; }
        } else { key_text(code, shift, d.caps && !control && !meta, self.layout)? };
        Some(Stroke { text, shift, control, alt, meta })
    }
}

fn key_text(code: u16, shift: bool, caps: bool, layout: Layout) -> Option<String> {
    let special = match code {
        1 => Some(Key::Escape), 14 => Some(Key::Backspace), 15 => Some(Key::Tab),
        28 | 96 => Some(Key::Return), 102 => Some(Key::Home), 103 => Some(Key::UpArrow),
        104 => Some(Key::PageUp), 105 => Some(Key::LeftArrow), 106 => Some(Key::RightArrow),
        107 => Some(Key::End), 108 => Some(Key::DownArrow), 109 => Some(Key::PageDown),
        110 => Some(Key::Insert), 111 => Some(Key::Delete), _ => None,
    };
    if let Some(key) = special { return Some(char::from(key).to_string()); }
    let letter = match code {
        16..=25 => "qwertyuiop".chars().nth((code - 16) as usize),
        30..=38 => "asdfghjkl".chars().nth((code - 30) as usize),
        44..=50 => "zxcvbnm".chars().nth((code - 44) as usize), _ => None,
    };
    if let Some(c) = letter { return Some(if shift ^ caps { c.to_ascii_uppercase() } else { c }.to_string()); }
    let (normal, shifted) = match code {
        2..=11 => ("1234567890".chars().nth((code-2) as usize)?, "!@#$%^&*()".chars().nth((code-2) as usize)?),
        12 => ('-', '_'), 13 => ('=', '+'), 26 => ('[', '{'), 27 => (']', '}'),
        39 => (';', ':'), 40 => ('\'', '"'), 41 => ('`', '~'), 43 => ('\\', '|'),
        51 => (',', '<'), 52 => ('.', '>'), 53 => ('/', '?'), 57 => (' ', ' '),
        55 => ('*','*'), 74 => ('-','-'), 78 => ('+','+'), 98 => ('/','/'),
        86 => ('\\', '|'), _ => return None,
    };
    let (normal, shifted) = if layout == Layout::Uk { match code {
        3 => ('2','"'), 4 => ('3','£'), 40 => ('\'','@'), 41 => ('`','¬'),
        43 => ('#','~'), _ => (normal,shifted),
    }} else { (normal,shifted) };
    Some(if shift { shifted } else { normal }.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(k: &mut Keyboard, device: &str, code: u16, value: i32) -> Option<Stroke> {
        k.feed(KeyboardEvent::Key { device: device.into(), code, value })
    }
    #[test]
    fn typing_repeat_caps_and_shift_are_distinct() {
        let mut k=Keyboard::default();
        assert!(key(&mut k,"folio",30,2).is_none());
        assert_eq!(key(&mut k,"folio",30,1).unwrap().text,"a");
        assert_eq!(key(&mut k,"folio",30,2).unwrap().text,"a");
        key(&mut k,"folio",30,0); key(&mut k,"folio",58,1);
        assert_eq!(key(&mut k,"folio",30,1).unwrap().text,"A");
        key(&mut k,"folio",30,0); key(&mut k,"folio",42,1);
        assert_eq!(key(&mut k,"folio",30,1).unwrap().text,"a");
    }
    #[test]
    fn disconnect_resets_only_that_keyboard_and_dropped_repeats_are_ignored() {
        let mut k=Keyboard::default();
        key(&mut k,"bt",29,1); key(&mut k,"folio",42,1);
        k.feed(KeyboardEvent::Reset { device:"bt".into() });
        assert!(!key(&mut k,"bt",30,1).unwrap().control);
        assert_eq!(key(&mut k,"folio",30,1).unwrap().text,"A");
        k.reset(); assert!(key(&mut k,"folio",30,2).is_none());
    }
    #[test]
    fn navigation_keeps_selection_modifiers_and_layouts_are_explicit() {
        let mut k=Keyboard::default(); key(&mut k,"bt",42,1); key(&mut k,"bt",29,1);
        let arrow=key(&mut k,"bt",105,1).unwrap();
        assert!(arrow.shift && arrow.control);
        assert_eq!(arrow.text,char::from(Key::LeftArrow).to_string());
        assert_eq!(key_text(4,true,false,Layout::Uk),Some("£".into()));
        assert_eq!(key_text(4,true,false,Layout::Us),Some("#".into()));
    }
}
