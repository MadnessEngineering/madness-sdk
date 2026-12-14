/// The platforms a binding resolves for. `CmdOrCtrl` is Cmd on a Mac and Ctrl
/// on the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

impl Platform {
    /// The platform this build runs on (anything that isn't macOS or Windows
    /// counts as Linux).
    pub const fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    /// Electron's `process.platform` name, which the spec files use.
    pub const fn electron_name(self) -> &'static str {
        match self {
            Platform::Mac => "darwin",
            Platform::Windows => "win32",
            Platform::Linux => "linux",
        }
    }

    pub fn from_electron_name(name: &str) -> Option<Platform> {
        match name {
            "darwin" => Some(Platform::Mac),
            "win32" => Some(Platform::Windows),
            "linux" => Some(Platform::Linux),
            _ => None,
        }
    }

    pub const fn is_mac(self) -> bool {
        matches!(self, Platform::Mac)
    }
}
