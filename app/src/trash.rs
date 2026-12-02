//! Deleting to the Recycle Bin, so a note or folder deleted from the file
//! tree can be put back from there (Windows' own file operation, with undo
//! allowed and no dialogs of its own: the app asks first).

use std::path::Path;

#[cfg(windows)]
pub fn delete(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW,
    };

    if !path.exists() {
        return Err("it isn't there any more".into());
    }
    // A list of paths, each ending in a null, the list in another.
    let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
        ..SHFILEOPSTRUCTW::default()
    };
    // SAFETY: `op` points at `from`, a double-null-terminated wide string
    // that outlives the call; no window, no progress title, no mappings.
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        return Err(format!("Windows said error {code:#x}"));
    }
    if op.fAnyOperationsAborted != 0 {
        return Err("it was stopped".into());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn delete(_path: &Path) -> Result<(), String> {
    Err("the Recycle Bin is only reached on Windows for now".into())
}

/// Opens Explorer with `path` selected.
#[cfg(windows)]
pub fn reveal(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn reveal(path: &Path) -> Result<(), String> {
    let folder = path.parent().unwrap_or(path);
    std::process::Command::new("xdg-open").arg(folder).spawn().map(|_| ()).map_err(|e| e.to_string())
}
