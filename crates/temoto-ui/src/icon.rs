//! Line icons from Lucide (ISC), drawn in the current text or accent color.

use iced::widget::svg;

macro_rules! icons {
    ($($name:ident => $file:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($name,)*
        }

        impl Icon {
            pub const ALL: &[Icon] = &[$(Icon::$name,)*];

            const fn bytes(self) -> &'static [u8] {
                match self {
                    $(Icon::$name => include_bytes!(concat!("../../../assets/icons/", $file, ".svg")),)*
                }
            }
        }
    };
}

icons! {
    Scan => "radar",
    Play => "play",
    Tune => "sliders-horizontal",
    Copy => "copy",
    Close => "x",
    Done => "check",
    Phone => "smartphone",
    Folder => "folder-open",
    Delete => "trash-2",
    Plus => "plus",
    Left => "chevron-left",
    Right => "chevron-right",
    Up => "chevron-up",
    Down => "chevron-down",
    Info => "info",
    Warning => "triangle-alert",
    Secure => "shield-check",
    Undo => "undo-2",
    Redo => "redo-2",
    Pair => "qr-code",
    Usb => "usb",
    Previous => "skip-back",
    Next => "skip-forward",
    Duplicate => "copy-plus",
    Remove => "minus",
    Reset => "rotate-ccw",
    Download => "download",
    Import => "file-input",
    Export => "file-output",
    Enlarge => "maximize-2",
}

impl Icon {
    pub fn handle(self) -> svg::Handle {
        svg::Handle::from_memory(self.bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_an_svg() {
        for icon in Icon::ALL {
            let text = std::str::from_utf8(icon.bytes()).unwrap();
            assert!(text.contains("<svg"), "{icon:?}");
            let _ = icon.handle();
        }
    }
}
