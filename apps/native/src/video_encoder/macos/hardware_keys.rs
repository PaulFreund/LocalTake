//! Check both exported data addresses before reading either pointer value.
//! This small boundary performs no CF work or session creation.
use std::ffi::{CStr, c_void};

const NAMES: [&CStr; 2] = [
    c"kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder",
    c"kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder",
];

/// # Safety
/// If both lookups return nonnull addresses, each must point to an aligned,
/// readable exported `*const T` data object for this call. Returned pointees
/// must remain valid for the caller's later use. An absent pair is never read.
pub(super) unsafe fn resolve<T>(
    available: bool,
    mut lookup: impl FnMut(&CStr) -> *mut c_void,
) -> Option<(*const T, *const T)> {
    if !available {
        return None;
    }
    let required = lookup(NAMES[0]).cast::<*const T>();
    let used = lookup(NAMES[1]).cast::<*const T>();
    if required.is_null() || used.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees the two present exported pointer objects.
    // No reference to a potentially absent CF value is constructed here.
    let (required, used) = unsafe { (required.read(), used.read()) };
    if required.is_null() || used.is_null() {
        return None;
    }
    Some((required, used))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;

    #[test]
    fn unavailable_os_performs_no_symbol_lookup() {
        // A bad resolver must be unreachable before the OS boundary.
        let result = unsafe { resolve::<u8>(false, |_| panic!("unavailable OS lookup")) };
        assert!(result.is_none());
    }

    #[test]
    fn either_missing_symbol_prevents_reading_the_other_data_address() {
        for missing in 0..2 {
            let mut names = Vec::new();
            // The present address is deliberately unreadable. A correct
            // missing-pair path must reject it before any data-object read.
            let result = unsafe {
                resolve::<u8>(true, |name| {
                    names.push(name.to_bytes().to_vec());
                    if names.len() - 1 == missing {
                        ptr::null_mut()
                    } else {
                        ptr::without_provenance_mut(1)
                    }
                })
            };
            assert!(result.is_none(), "missing index {missing}");
            assert_eq!(
                names,
                [
                    b"kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder".to_vec(),
                    b"kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder".to_vec()
                ]
            );
        }
    }

    #[test]
    fn either_null_exported_value_rejects_the_complete_pair() {
        let value = 17u8;
        for nulls in 1..=3 {
            let globals = [
                if nulls & 1 != 0 { ptr::null() } else { &value },
                if nulls & 2 != 0 { ptr::null() } else { &value },
            ];
            let mut index = 0;
            let result = unsafe {
                resolve::<u8>(true, |_| {
                    let address = ptr::from_ref(&globals[index]).cast_mut().cast();
                    index += 1;
                    address
                })
            };
            assert!(result.is_none(), "null mask {nulls}");
            assert_eq!(index, 2);
        }
    }

    #[test]
    fn complete_pair_reads_exported_pointer_values_without_substitution() {
        let values = [11u8, 29u8];
        let globals = [ptr::from_ref(&values[0]), ptr::from_ref(&values[1])];
        let mut index = 0;
        let result = unsafe {
            resolve::<u8>(true, |_| {
                let address = ptr::from_ref(&globals[index]).cast_mut().cast();
                index += 1;
                address
            })
        };
        assert_eq!(result, Some((globals[0], globals[1])));
        assert_eq!(index, 2);
    }
}
