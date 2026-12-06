//! Secure Boot state inspection via efivarfs — the SigmaOS equivalent
//! of `mokutil --sb-state` / shim's state report.

use efivar::efivars;
use efivar::{names, EfiGuid, EfiVariable};
use std::io;
use std::path::Path;

/// Snapshot of Secure Boot–relevant NVRAM state.
#[derive(Debug, Clone)]
pub struct SecureBootState {
    /// `SecureBoot` variable value (None if absent/unreadable).
    pub secure_boot: Option<bool>,
    /// `SetupMode` variable value.
    pub setup_mode: Option<bool>,
    /// Signature databases present: (label, bytes).
    pub databases: Vec<(String, usize)>,
    /// Whether the shim MOK list variable exists.
    pub mok_list_present: bool,
    /// All variable names found (for diagnostics).
    pub variable_count: usize,
}

fn read_u8_var(dir: &Path, name: &str, guid: &EfiGuid) -> io::Result<Option<bool>> {
    match efivars::read_one(dir, name, guid)? {
        Some(v) => Ok(v.as_u8().map(|b| b != 0)),
        None => Ok(None),
    }
}

/// Read Secure Boot state from `dir` (default efivarfs).
pub fn read_state(dir: &Path) -> io::Result<SecureBootState> {
    let secure_boot = read_u8_var(dir, names::SECURE_BOOT, &EfiGuid::GLOBAL)?;
    let setup_mode = read_u8_var(dir, names::SETUP_MODE, &EfiGuid::GLOBAL)?;

    let mut databases = Vec::new();
    for (label, var_name, guid) in [
        ("PK", names::PLATFORM_KEY, EfiGuid::GLOBAL),
        ("KEK", names::KEY_EXCHANGE_KEY, EfiGuid::GLOBAL),
        ("db", names::DB, EfiGuid::GLOBAL),
        ("dbx", names::DBX, EfiGuid::GLOBAL),
    ] {
        if let Some(v) = efivars::read_one(dir, var_name, &guid)? {
            databases.push((label.to_string(), v.data.len()));
        }
    }

    let mok = efivars::find_by_name(dir, names::MOK_LIST)?;
    let all = efivars::read_all(dir)?;
    Ok(SecureBootState {
        secure_boot,
        setup_mode,
        databases,
        mok_list_present: !mok.is_empty(),
        variable_count: all.len(),
    })
}

/// Human-readable status lines (like `mokutil --sb-state`).
pub fn status_lines(state: &SecureBootState) -> Vec<String> {
    let mut out = Vec::new();
    out.push(format!(
        "SecureBoot: {}",
        match state.secure_boot {
            Some(true) => "enabled",
            Some(false) => "disabled",
            None => "unknown (variable absent)",
        }
    ));
    out.push(format!(
        "SetupMode: {}",
        match state.setup_mode {
            Some(true) => "enabled",
            Some(false) => "disabled",
            None => "unknown",
        }
    ));
    for (label, bytes) in &state.databases {
        out.push(format!("{label}: present ({bytes} bytes)"));
    }
    out.push(format!(
        "MokList: {}",
        if state.mok_list_present {
            "present"
        } else {
            "absent"
        }
    ));
    out.push(format!("efi variables: {}", state.variable_count));
    out
}

/// Read a single named variable for `get`-style display.
pub fn get_var(dir: &Path, name: &str) -> io::Result<Vec<EfiVariable>> {
    efivars::find_by_name(dir, name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        efivars::write_one(&dir, names::SECURE_BOOT, &EfiGuid::GLOBAL, 0x6, &[1]).unwrap();
        efivars::write_one(&dir, names::SETUP_MODE, &EfiGuid::GLOBAL, 0x6, &[0]).unwrap();
        efivars::write_one(&dir, names::DB, &EfiGuid::GLOBAL, 0x7, &[0u8; 64]).unwrap();
        efivars::write_one(&dir, names::MOK_LIST, &EfiGuid::SHIM, 0x7, &[0u8; 8]).unwrap();
        (tmp, dir)
    }

    #[test]
    fn state_reads_vars_aaa() {
        let (_t, dir) = fixture();
        let st = read_state(&dir).unwrap();
        assert_eq!(st.secure_boot, Some(true));
        assert_eq!(st.setup_mode, Some(false));
        assert!(st.mok_list_present);
        assert!(st.databases.iter().any(|(l, _)| l == "db"));
        let lines = status_lines(&st);
        assert!(lines.iter().any(|l| l.contains("SecureBoot: enabled")));
        assert!(lines.iter().any(|l| l.contains("SetupMode: disabled")));
    }

    #[test]
    fn absent_vars_report_unknown_aaa() {
        let tmp = tempfile::tempdir().unwrap();
        let st = read_state(tmp.path()).unwrap();
        assert_eq!(st.secure_boot, None);
        assert!(!st.mok_list_present);
        let lines = status_lines(&st);
        assert!(lines.iter().any(|l| l.contains("unknown")));
    }
}
