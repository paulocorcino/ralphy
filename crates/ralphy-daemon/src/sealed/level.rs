//! The words of a protection level (ADR-0109 D7). The Settings page, `ralphy doctor` and the
//! reply of the daemon all take them from here.

use super::ProtectionLevel;

impl ProtectionLevel {
    /// What a person reads for this level.
    pub fn words(self) -> &'static str {
        match self {
            ProtectionLevel::System => "Protected by the system",
            ProtectionLevel::ThisMachine => "Tied to this computer",
            ProtectionLevel::OwnerOnly => "Not protected: a copy opens anywhere",
        }
    }

    /// What this level means for a copy of the files of the store.
    pub fn detail(self) -> &'static str {
        match self {
            ProtectionLevel::System => {
                "a copy of these files does not open for another account or on another computer"
            }
            ProtectionLevel::ThisMachine => {
                "a copy does not open on another computer unless the system files of this one go \
                 with it"
            }
            ProtectionLevel::OwnerOnly => "the files are only closed to other accounts",
        }
    }

    /// The word of this level in a reply of the daemon.
    pub fn wire(self) -> &'static str {
        match self {
            ProtectionLevel::System => "system",
            ProtectionLevel::ThisMachine => "this-machine",
            ProtectionLevel::OwnerOnly => "owner-only",
        }
    }
}
