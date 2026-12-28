//! Godot's keys by the names the config has for them.
use godot::classes::InputEventKey;
use godot::global::{Key, KeyLocation};
use godot::obj::EngineEnum;
use godot::prelude::*;

pub fn name(e: &Gd<InputEventKey>) -> Option<String> {
    if let Some(n) = known(e.get_physical_keycode(), e.get_location() == KeyLocation::RIGHT) { return Some(n); }
    let c = godot::classes::Os::singleton().get_keycode_string(e.get_keycode()).to_string().to_lowercase();
    if c.chars().count() == 1 { return Some(c); }
    char::from_u32(e.get_keycode().ord() as u32 & 0x1f_ffff).filter(|c| !c.is_control()).map(|c| c.to_lowercase().to_string())
}

/// The name of a key that writes nothing, wherever the letters lie.
fn known(k: Key, right: bool) -> Option<String> {
    let side = |n: &str| format!("{} {n}", if right { "right" } else { "left" });
    let numbers = [Key::KP_0, Key::KP_1, Key::KP_2, Key::KP_3, Key::KP_4, Key::KP_5, Key::KP_6, Key::KP_7, Key::KP_8, Key::KP_9];
    if let Some(n) = numbers.iter().position(|n| *n == k) { return Some(format!("[{n}]")); }
    let functions = [Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12];
    if let Some(n) = functions.iter().position(|n| *n == k) { return Some(format!("f{}", n + 1)); }
    let named = [(Key::KP_PERIOD, "[.]"), (Key::KP_DIVIDE, "[/]"), (Key::KP_MULTIPLY, "[*]"), (Key::KP_SUBTRACT, "[-]"), (Key::KP_ADD, "[+]"), (Key::KP_ENTER, "enter"),
        (Key::UP, "up"), (Key::DOWN, "down"), (Key::LEFT, "left"), (Key::RIGHT, "right"), (Key::SPACE, "space"), (Key::ENTER, "return"), (Key::ESCAPE, "escape"), (Key::TAB, "tab"),
        (Key::BACKSPACE, "backspace"), (Key::INSERT, "insert"), (Key::DELETE, "delete"), (Key::HOME, "home"), (Key::END, "end"), (Key::PAGEUP, "page up"), (Key::PAGEDOWN, "page down"),
        (Key::PAUSE, "pause"), (Key::CAPSLOCK, "caps lock"), (Key::NUMLOCK, "numlock"), (Key::SCROLLLOCK, "scroll lock"), (Key::PRINT, "print screen"), (Key::MENU, "menu")];
    if let Some(n) = named.iter().find(|n| n.0 == k) { return Some(n.1.into()); }
    match k {
        Key::SHIFT => Some(side("shift")),
        Key::CTRL => Some(side("ctrl")),
        Key::ALT => Some(side("alt")),
        Key::META => Some(side("super")),
        _ => None,
    }
}

/// The key the menu takes it for.
pub fn meant(k: Key, place: Key) -> Option<egui::Key> {
    use egui::Key as E;
    let named = [(Key::UP, E::ArrowUp), (Key::DOWN, E::ArrowDown), (Key::LEFT, E::ArrowLeft), (Key::RIGHT, E::ArrowRight), (Key::ENTER, E::Enter), (Key::KP_ENTER, E::Enter), (Key::ESCAPE, E::Escape),
        (Key::TAB, E::Tab), (Key::BACKTAB, E::Tab), (Key::SPACE, E::Space), (Key::BACKSPACE, E::Backspace), (Key::INSERT, E::Insert), (Key::DELETE, E::Delete), (Key::HOME, E::Home), (Key::END, E::End), (Key::PAGEUP, E::PageUp), (Key::PAGEDOWN, E::PageDown),
        (Key::MINUS, E::Minus), (Key::EQUAL, E::Equals), (Key::PLUS, E::Plus)];
    if let Some(n) = named.iter().find(|n| n.0 == k || n.0 == place) { return Some(n.1); }
    char::from_u32(k.ord() as u32).filter(char::is_ascii_alphanumeric).and_then(|c| E::from_name(&c.to_ascii_uppercase().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_called_what_the_config_calls_them() {
        for (k, right, want) in [(Key::SHIFT, false, "left shift"), (Key::CTRL, true, "right ctrl"), (Key::SPACE, false, "space"), (Key::UP, false, "up"), (Key::PAUSE, false, "pause"), (Key::F12, false, "f12"),
            (Key::ENTER, false, "return"), (Key::KP_ENTER, false, "enter"), (Key::KP_8, false, "[8]"), (Key::KP_ADD, false, "[+]"), (Key::PAGEUP, false, "page up")] {
            assert_eq!(known(k, right).as_deref(), Some(want));
        }
        assert_eq!(known(Key::W, false), None, "a letter is called what it writes");
    }

    #[test]
    fn the_menu_hears_arrows_letters_and_enter() {
        for (k, want) in [(Key::DOWN, egui::Key::ArrowDown), (Key::KP_ENTER, egui::Key::Enter), (Key::A, egui::Key::A), (Key::KEY_7, egui::Key::Num7), (Key::ESCAPE, egui::Key::Escape)] {
            assert_eq!(meant(k, k), Some(want));
        }
        assert_eq!(meant(Key::VOLUMEUP, Key::VOLUMEUP), None);
    }
}
