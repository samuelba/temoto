//! The size of the editor's window. Only the size: on Wayland the compositor places windows.

use serde::{Deserialize, Serialize};

/// The size of the window in logical pixels when it is not maximized, and whether it was
/// maximized. Leaving the maximized state goes back to that size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Geometry {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for Geometry {
    fn default() -> Self {
        Self {
            width: 1280.0,
            height: 840.0,
            maximized: false,
        }
    }
}

impl Geometry {
    /// Takes in that the window is now this large. A maximized window keeps the size it had
    /// before; a size of nothing, as a minimized window may report, is ignored.
    #[must_use]
    pub fn resized(self, width: f32, height: f32, maximized: bool) -> Self {
        if maximized || width < 1.0 || height < 1.0 {
            return Self { maximized, ..self };
        }
        Self {
            width,
            height,
            maximized,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_maximized_window_keeps_the_size_to_go_back_to() {
        let small = Geometry::default().resized(1000.0, 700.0, false);
        let large = small.resized(2560.0, 1440.0, true);
        assert_eq!(
            large,
            Geometry {
                maximized: true,
                ..small
            }
        );
        assert_eq!(large.resized(1000.0, 700.0, false), small);
        assert_eq!(small.resized(0.0, 0.0, false), small);
    }
}
