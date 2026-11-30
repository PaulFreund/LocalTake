//! Read-only security facts shared by the picker and microphone preflight.
//! No entitlement, signature, identity or OS policy is changed here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entitlement {
    Absent,
    Boolean(bool),
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Runtime {
    Plain,
    Hardened,
    Unknown,
}
impl Runtime {
    fn from_signature_flags(flags: Option<i64>) -> Self {
        match flags.and_then(|value| u32::try_from(value).ok()) {
            Some(flags) if flags & 0x10000 != 0 => Self::Hardened,
            Some(_) => Self::Plain,
            None => Self::Unknown,
        }
    }
}
#[cfg(target_os = "macos")]
mod platform;
#[cfg(target_os = "macos")]
pub(crate) use platform::{entitlement, runtime};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_requires_valid_unsigned_flags_and_preserves_the_sdk_runtime_bit() {
        for flags in [
            None,
            Some(-1),
            Some(i64::MAX),
            Some(i64::from(u32::MAX) + 1),
        ] {
            assert_eq!(Runtime::from_signature_flags(flags), Runtime::Unknown);
        }
        for flags in [0, 2, 0x20000] {
            assert_eq!(Runtime::from_signature_flags(Some(flags)), Runtime::Plain);
            assert_eq!(
                Runtime::from_signature_flags(Some(flags | 0x10000)),
                Runtime::Hardened
            );
        }
    }
}
