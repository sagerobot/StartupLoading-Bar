use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// IMAGE_SUBSYSTEM_WINDOWS_GUI
const IMAGE_SUBSYSTEM_WINDOWS_GUI: u16 = 2;

/// Whether the PE file's optional header declares the Windows GUI subsystem
/// (windowed *or* tray apps). Console/service binaries are `Some(false)`; `None`
/// means the file couldn't be read as a PE, so callers can fail open.
///
/// Reads only the headers: startup apps are often 100+ MB Electron binaries and
/// this runs in the middle of the logon disk storm.
pub fn is_gui_subsystem(path: &str) -> Option<bool> {
    let mut file = File::open(path).ok()?;
    let mut dos = [0u8; 64];
    file.read_exact(&mut dos).ok()?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let pe_offset = u32::from_le_bytes(dos[0x3c..0x40].try_into().ok()?);
    file.seek(SeekFrom::Start(pe_offset as u64)).ok()?;
    // Signature (4) + COFF header (20) + optional header up to and including
    // Subsystem, which sits at offset 68 in both PE32 and PE32+.
    let mut pe = [0u8; 4 + 20 + 70];
    file.read_exact(&mut pe).ok()?;
    if &pe[..4] != b"PE\0\0" {
        return None;
    }
    let subsystem = u16::from_le_bytes([pe[4 + 20 + 68], pe[4 + 20 + 69]]);
    Some(subsystem == IMAGE_SUBSYSTEM_WINDOWS_GUI)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notepad_is_gui_subsystem() {
        // notepad.exe is a Windows GUI-subsystem binary on all installs.
        assert_eq!(is_gui_subsystem(r"C:\Windows\System32\notepad.exe"), Some(true));
    }

    #[test]
    fn thirty_two_bit_exe_is_parsed_too() {
        assert_eq!(is_gui_subsystem(r"C:\Windows\SysWOW64\notepad.exe"), Some(true));
    }

    #[test]
    fn cmd_is_not_gui_subsystem() {
        // cmd.exe is a console-subsystem binary.
        assert_eq!(is_gui_subsystem(r"C:\Windows\System32\cmd.exe"), Some(false));
    }

    #[test]
    fn unreadable_or_non_pe_is_unknown() {
        assert_eq!(is_gui_subsystem(r"C:\does\not\exist.exe"), None);
        assert_eq!(is_gui_subsystem(r"C:\Windows\win.ini"), None);
    }
}
