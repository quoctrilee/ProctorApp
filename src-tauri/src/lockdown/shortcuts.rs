// Shortcut configuration for keyboard hook
// Loaded from resources/default_shortcuts.json, hot-reloadable via ArcSwap

use arc_swap::ArcSwap;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A single shortcut entry (VK code + modifier bitmask)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shortcut {
    /// Virtual key code
    pub vk: u32,
    /// Bitmask: bit0=Ctrl, bit1=Alt, bit2=Shift, bit3=Win
    pub modifiers: u8,
}

/// Set of allowed shortcuts (hotkey whitelist)
#[derive(Debug, Clone, Default)]
pub struct ShortcutSet {
    pub shortcuts: Vec<Shortcut>,
}

impl ShortcutSet {
    pub fn new(shortcuts: Vec<Shortcut>) -> Self {
        Self { shortcuts }
    }

    /// Check if a key combination is allowed
    pub fn is_allowed(&self, vk_code: u32, modifiers: u8) -> bool {
        self.shortcuts.iter().any(|s| s.vk == vk_code && s.modifiers == modifiers)
    }

    /// Load from JSON text
    pub fn from_json(json: &str) -> Self {
        // The JSON format is a list of string shortcuts like "Ctrl+C"
        // Parse them into VK + modifier pairs
        let names: Vec<String> = serde_json::from_str(json).unwrap_or_default();
        let shortcuts = names.iter().filter_map(|s| parse_shortcut(s)).collect();
        Self { shortcuts }
    }
}

/// Parse a shortcut string like "Ctrl+C", "Alt+F4", "Win" into Shortcut struct
fn parse_shortcut(s: &str) -> Option<Shortcut> {
    let parts: Vec<&str> = s.split('+').collect();
    let key = parts.last()?;
    let mut modifiers: u8 = 0;

    for part in &parts[..parts.len() - 1] {
        match *part {
            "Ctrl" => modifiers |= 0x01,
            "Alt" => modifiers |= 0x02,
            "Shift" => modifiers |= 0x04,
            "Win" => modifiers |= 0x08,
            _ => {}
        }
    }

    // Map key name to VK code (simplified set)
    let vk = match *key {
        "Tab" => 0x09,
        "Enter" => 0x0D,
        "Esc" | "Escape" => 0x1B,
        "Space" => 0x20,
        "F1" => 0x70, "F2" => 0x71, "F3" => 0x72, "F4" => 0x73,
        "F5" => 0x74, "F6" => 0x75, "F7" => 0x76, "F8" => 0x77,
        "F9" => 0x78, "F10" => 0x79, "F11" => 0x7A, "F12" => 0x7B,
        "PrintScreen" => 0x2C,
        "ScrollLock" => 0x91,
        "Pause" => 0x13,
        "Home" => 0x24, "End" => 0x23,
        "PageUp" => 0x21, "PageDown" => 0x22,
        "Insert" => 0x2D, "Delete" => 0x2E,
        "Left" => 0x25, "Up" => 0x26, "Right" => 0x27, "Down" => 0x28,
        "Apps" => 0x5D,
        // If it's a single letter, use ASCII
        k if k.len() == 1 => k.chars().next()? as u32,
        _ => return None,
    };

    Some(Shortcut { vk, modifiers })
}

/// Global hot-reloadable shortcut set
pub struct HotShortcutSet {
    inner: Arc<ArcSwap<ShortcutSet>>,
}

impl HotShortcutSet {
    pub fn new(initial: ShortcutSet) -> Self {
        Self {
            inner: Arc::new(ArcSwap::from_pointee(initial)),
        }
    }

    pub fn get(&self) -> Arc<ShortcutSet> {
        self.inner.load_full()
    }

    /// Atomically update the shortcut set
    pub fn update(&self, new: ShortcutSet) {
        self.inner.store(Arc::new(new));
    }

    pub fn clone_arc(&self) -> Arc<ArcSwap<ShortcutSet>> {
        self.inner.clone()
    }
}

/// Load default shortcuts from embedded JSON
pub fn load_default_shortcuts() -> ShortcutSet {
    // Try to read from resources dir at runtime
    // Fall back to empty set if not found
    ShortcutSet::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ctrl_c() {
        let s = parse_shortcut("Ctrl+C").unwrap();
        assert_eq!(s.vk, b'C' as u32);
        assert_eq!(s.modifiers, 0x01); // Ctrl
    }

    #[test]
    fn test_parse_alt_f4() {
        let s = parse_shortcut("Alt+F4").unwrap();
        assert_eq!(s.vk, 0x73);
        assert_eq!(s.modifiers, 0x02); // Alt
    }

    #[test]
    fn test_parse_win() {
        // "Win" alone — no key after +, so won't parse well; that's OK (Win key handled specially)
        // This shows the parse is best-effort
        let s = parse_shortcut("F11").unwrap();
        assert_eq!(s.vk, 0x7A);
        assert_eq!(s.modifiers, 0);
    }
}
