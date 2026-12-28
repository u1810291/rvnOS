//! Which aborts may be copy-on-write faults, and which may be the effect of break-before-make.
//! ESR_EL1 field names and encodings: Arm ARM, ESR_EL1, "ISS encoding for an exception from a
//! Data Abort".

/// EC: data abort from a lower exception level.
const EC_DABT_LOWER: u64 = 0x24;
/// EC: data abort taken without a change in exception level.
const EC_DABT_CURRENT: u64 = 0x25;
/// DFSC 0b0011LL: permission fault at level LL.
const DFSC_PERMISSION: u64 = 0x0c;
/// DFSC 0b0001LL: translation fault at level LL.
const DFSC_TRANSLATION: u64 = 0x04;
const DFSC_EXCEPT_LEVEL: u64 = 0x3c;
/// The access was a write.
const WNR: u64 = 1 << 6;
/// The fault was on a stage 2 walk of a stage 1 table.
const S1PTW: u64 = 1 << 7;
/// Caused by a cache maintenance or address translation instruction, which report WnR = 1
/// without being writes.
const CM: u64 = 1 << 8;
/// FAR_ELx is not valid.
const FNV: u64 = 1 << 10;

/// Whether `esr` says a data write was refused by the permissions of a valid translation, with
/// the address in FAR_ELx. Translation and access flag faults have other DFSC values.
pub fn is_write_permission_fault(esr: u64) -> bool {
    matches!((esr >> 26) & 0x3f, EC_DABT_LOWER | EC_DABT_CURRENT)
        && esr & DFSC_EXCEPT_LEVEL == DFSC_PERMISSION
        && esr & WNR != 0
        && esr & (S1PTW | CM | FNV) == 0
}

/// Whether `esr` says a data access found no valid translation, with the address in FAR_ELx.
/// While another CPU replaces a page's entry (break-before-make) the entry is invalid for a
/// moment, and an access to a mapped page takes this fault. Instruction aborts are left out:
/// only writable pages are replaced that way, and a writable page is never executable.
pub fn is_translation_fault(esr: u64) -> bool {
    matches!((esr >> 26) & 0x3f, EC_DABT_LOWER | EC_DABT_CURRENT)
        && esr & DFSC_EXCEPT_LEVEL == DFSC_TRANSLATION
        && esr & (S1PTW | CM | FNV) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn esr(ec: u64, iss: u64) -> u64 {
        ec << 26 | 1 << 25 | iss
    }

    #[test]
    fn only_write_permission_data_aborts() {
        for ec in [EC_DABT_LOWER, EC_DABT_CURRENT] {
            for level in 0..4 {
                assert!(is_write_permission_fault(esr(ec, WNR | 0x0c | level)));
                // A read.
                assert!(!is_write_permission_fault(esr(ec, 0x0c | level)));
                // Address size, translation, access flag faults.
                for dfsc in [0x00, 0x04, 0x08] {
                    assert!(!is_write_permission_fault(esr(ec, WNR | dfsc | level)));
                }
            }
            // External abort, alignment fault.
            for dfsc in [0x10, 0x21] {
                assert!(!is_write_permission_fault(esr(ec, WNR | dfsc)));
            }
            for other in [S1PTW, CM, FNV] {
                assert!(!is_write_permission_fault(esr(ec, WNR | 0x0f | other)));
            }
        }
        // Instruction aborts and a system call.
        for ec in [0x20, 0x21, 0x15] {
            assert!(!is_write_permission_fault(esr(ec, WNR | 0x0f)));
        }
    }

    #[test]
    fn only_translation_data_aborts() {
        for ec in [EC_DABT_LOWER, EC_DABT_CURRENT] {
            for level in 0..4 {
                for write in [0, WNR] {
                    assert!(is_translation_fault(esr(ec, write | 0x04 | level)));
                    // Address size, access flag, permission faults.
                    for dfsc in [0x00, 0x08, 0x0c] {
                        assert!(!is_translation_fault(esr(ec, write | dfsc | level)));
                    }
                }
            }
            // External abort, alignment fault.
            for dfsc in [0x10, 0x14, 0x21] {
                assert!(!is_translation_fault(esr(ec, dfsc)));
            }
            for other in [S1PTW, CM, FNV] {
                assert!(!is_translation_fault(esr(ec, 0x07 | other)));
            }
        }
        // Instruction aborts and a system call.
        for ec in [0x20, 0x21, 0x15] {
            assert!(!is_translation_fault(esr(ec, 0x07)));
        }
    }
}
