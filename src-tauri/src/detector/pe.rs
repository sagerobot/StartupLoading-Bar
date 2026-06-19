/// IMAGE_SUBSYSTEM_WINDOWS_GUI
const IMAGE_SUBSYSTEM_WINDOWS_GUI: u16 = 2;

/// Returns true if the PE file's optional header declares the Windows GUI
/// subsystem (windowed *or* tray apps). Console/service binaries are GUI=false.
/// On any read/parse failure returns false — callers that want fail-open should
/// handle that explicitly.
pub fn is_gui_subsystem(path: &str) -> bool {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(_) => return false,
    };
    match goblin::pe::PE::parse(&bytes) {
        Ok(pe) => pe
            .header
            .optional_header
            .map(|oh| oh.windows_fields.subsystem == IMAGE_SUBSYSTEM_WINDOWS_GUI)
            .unwrap_or(false),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notepad_is_gui_subsystem() {
        // notepad.exe is a Windows GUI-subsystem binary on all installs.
        assert!(is_gui_subsystem(r"C:\Windows\System32\notepad.exe"));
    }

    #[test]
    fn cmd_is_not_gui_subsystem() {
        // cmd.exe is a console-subsystem binary.
        assert!(!is_gui_subsystem(r"C:\Windows\System32\cmd.exe"));
    }

    #[test]
    fn missing_file_is_not_gui() {
        assert!(!is_gui_subsystem(r"C:\does\not\exist.exe"));
    }
}
