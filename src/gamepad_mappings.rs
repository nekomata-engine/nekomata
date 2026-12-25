//! Gamepad mappings: which of a gamepad's raw buttons and axes is A, Start
//! or the left stick. sola-raylib bundles SDL's community database; this
//! module holds nekomata's own additions ([`EXTRA`]) and asks GLFW whether
//! a connected gamepad has a mapping at all. Without one raylib still
//! reports the gamepad as available, but every button reads as up.

use std::ffi::{CStr, c_char, c_int};

/// nekomata's own mappings, for `RaylibBuilder::gamepad_mappings`. Each
/// line names its platform, and GLFW skips the lines of the others.
pub const EXTRA: &str = include_str!("../assets/gamepads.txt");

// GLFW is linked in with raylib, which wraps neither function. raylib's
// gamepad slot is GLFW's joystick ID.
unsafe extern "C" {
    fn glfwJoystickIsGamepad(jid: c_int) -> c_int;
    fn glfwGetJoystickGUID(jid: c_int) -> *const c_char;
}

/// The GUID of the gamepad in `slot` if no mapping fits it, `None` if one
/// does or the slot is empty. Takes the raylib handle as proof that the
/// window, and so GLFW, is up.
pub fn unmapped_guid(_rl: &sola_raylib::RaylibHandle, slot: i32) -> Option<String> {
    // SAFETY: GLFW is initialized and the handle keeps us on its thread.
    // GLFW checks `slot` itself, and the GUID string stays valid until the
    // gamepad disconnects, which only event polling can notice.
    unsafe {
        if glfwJoystickIsGamepad(slot) != 0 {
            return None;
        }
        let guid = glfwGetJoystickGUID(slot);
        (!guid.is_null()).then(|| CStr::from_ptr(guid).to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapping(guid: &str) -> Option<&'static str> {
        EXTRA.lines().find(|l| l.split(',').next() == Some(guid))
    }

    /// The GUID GLFW builds on Linux for a device with no vendor or
    /// product ID: the bus, then the first 11 bytes of its name.
    fn guid_from_name(bus: u8, name: &str) -> String {
        let name: String = name.bytes().take(11).map(|b| format!("{b:02x}")).collect();
        format!("{bus:02x}000000{name}00")
    }

    #[test]
    fn a_luna_over_bluetooth_on_linux_has_a_mapping() {
        let line = mapping(&guid_from_name(0x05, "Luna Gamepad")).expect("no Luna mapping");
        assert!(line.contains(",platform:Linux,"));
    }

    #[test]
    fn every_mapping_is_a_line_glfw_can_parse() {
        let lines = EXTRA
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'));
        for line in lines {
            let mut fields = line.strip_suffix(',').expect(line).split(',');
            let guid = fields.next().unwrap();
            assert_eq!(guid.len(), 32, "{line}");
            assert!(
                guid.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "{line}"
            );
            // GLFW holds the name in 128 bytes and the line in 1024.
            assert!(fields.next().is_some_and(|name| name.len() < 128), "{line}");
            assert!(line.len() < 1024, "{line}");
            let controls: Vec<_> = fields.map(|f| f.split_once(':').expect(line)).collect();
            for needed in ["a", "b", "x", "y", "start", "leftx", "lefty", "platform"] {
                assert!(
                    controls.iter().any(|(k, _)| *k == needed),
                    "{needed}: {line}"
                );
            }
        }
    }
}
