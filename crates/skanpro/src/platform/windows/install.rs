//! What installing touches on Windows (D-078): the drives to choose from,
//! the shortcuts in the Start menu and on the desktop, SKANPro's entry in
//! Windows' list of apps (per user: no administrator is asked for), and
//! whether a SKANPro runs on a profile.

use crate::platform::Drive;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use webview2_com::take_pwstr;
use windows::core::{w, Interface, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, MAX_PATH};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Shell::{IShellLinkW, SHGetKnownFolderPath, ShellLink, FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, KF_FLAG_DEFAULT};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
/// SKANPro's entry in Windows' list of apps, for this user.
const UNINSTALL_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SKANPro");
const LINK_NAME: &str = "SKANPro.lnk";
/// `CREATE_NO_WINDOW`: a console program started without a console.
const NO_WINDOW: u32 = 0x0800_0000;

/// The drives SKANPro can go on: the ones inside the computer and the
/// ones plugged in, with their free space. A card reader without a card
/// is left out.
pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_uppercase();
    (0u8..26)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let letter = char::from(b'A' + i);
            let root = HSTRING::from(format!("{letter}:\\"));
            // SAFETY: plain calls with buffers of the size given.
            let kind = unsafe { GetDriveTypeW(&root) };
            if kind != DRIVE_FIXED && kind != DRIVE_REMOVABLE {
                return None;
            }
            let (mut free, mut total) = (0u64, 0u64);
            unsafe { GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None) }.ok()?;
            let mut name = [0u16; MAX_PATH as usize + 1];
            let label = match unsafe { GetVolumeInformationW(&root, Some(&mut name), None, None, None, None) } {
                Ok(()) => String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(0)]),
                Err(_) => String::new(),
            };
            Some(Drive { letter: letter.to_string(), label, free, total, system: format!("{letter}:") == system, removable: kind == DRIVE_REMOVABLE })
        })
        .collect()
}

fn known(folder: &GUID) -> Option<PathBuf> {
    // SAFETY: the string Windows gives is freed by `take_pwstr`.
    let text = unsafe { SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None) }.ok()?;
    Some(PathBuf::from(take_pwstr(text))).filter(|p| !p.as_os_str().is_empty())
}

/// Where SKANPro goes when nobody says otherwise: the per-user programs
/// folder, as VS Code and Discord do (no administrator needed).
pub fn default_install_folder() -> PathBuf {
    known(&FOLDERID_LocalAppData)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("C:\\"))
        .join("Programs")
        .join("SKANPro")
}

/// The shortcuts SKANPro makes: the Start menu's, and the desktop's (true).
fn links() -> Vec<(PathBuf, bool)> {
    [(known(&FOLDERID_Programs), false), (known(&FOLDERID_Desktop), true)].into_iter().filter_map(|(dir, desktop)| Some((dir?.join(LINK_NAME), desktop))).collect()
}

/// COM on this thread for as long as `work` takes.
fn with_com<T>(work: impl FnOnce() -> windows::core::Result<T>) -> windows::core::Result<T> {
    // SAFETY: balanced with the uninitialise below when it succeeded.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let result = work();
    if com {
        unsafe { CoUninitialize() };
    }
    result
}

/// Shortcuts to `program` in the Start menu and, if `desktop`, on the
/// desktop (where Windows says those are: a desktop moved to OneDrive too).
pub fn add_shortcuts(program: &Path, desktop: bool) -> Result<(), String> {
    with_com(|| {
        for (path, on_desktop) in links() {
            if on_desktop && !desktop {
                continue;
            }
            // SAFETY: COM calls on interfaces that live to the end of the loop.
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&HSTRING::from(program.as_os_str()))?;
                if let Some(dir) = program.parent() {
                    link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
                }
                link.SetIconLocation(&HSTRING::from(program.as_os_str()), 0)?;
                link.SetDescription(w!("SKANPro"))?;
                link.cast::<IPersistFile>()?.Save(&HSTRING::from(path.as_os_str()), true)?;
            }
        }
        Ok(())
    })
    .map_err(|e| e.message())
}

/// What a shortcut opens.
fn target_of(link: &Path) -> Option<PathBuf> {
    with_com(|| {
        // SAFETY: as above; the buffer is as long as said.
        unsafe {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shell.cast::<IPersistFile>()?.Load(&HSTRING::from(link.as_os_str()), STGM_READ)?;
            let mut path = [0u16; 32768];
            shell.GetPath(&mut path, std::ptr::null_mut(), 0)?;
            Ok(PathBuf::from(String::from_utf16_lossy(&path[..path.iter().position(|c| *c == 0).unwrap_or(0)])))
        }
    })
    .ok()
}

/// The shortcuts that open the program in `dir`, and only those: another
/// copy of SKANPro elsewhere keeps its own.
pub fn remove_shortcuts(dir: &Path) {
    for (path, _) in links() {
        if target_of(&path).is_some_and(|target| target.parent().is_some_and(|parent| same_folder(parent, dir))) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().trim_end_matches('\\').to_lowercase();
    plain(a) == plain(b)
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect()
}

/// SKANPro in Windows' list of apps ("Installed apps"), with what removes
/// it. Without a publisher: SKANPro names nobody (CLAUDE.md).
pub fn register_app(dir: &Path, program: &Path, version: &str, size_kb: u32) -> Result<(), String> {
    let program = program.to_string_lossy();
    let texts = [
        (w!("DisplayName"), "SKANPro".to_string()),
        (w!("DisplayVersion"), version.to_string()),
        (w!("DisplayIcon"), format!("{program},0")),
        (w!("InstallLocation"), dir.to_string_lossy().into_owned()),
        (w!("UninstallString"), format!("\"{program}\" --uninstall")),
        (w!("QuietUninstallString"), format!("\"{program}\" --uninstall --quiet")),
    ];
    let numbers = [(w!("NoModify"), 1u32), (w!("NoRepair"), 1), (w!("EstimatedSize"), size_kb)];
    // SAFETY: the key is closed before returning; the data outlive the calls.
    unsafe {
        let mut key = HKEY::default();
        let made = RegCreateKeyExW(HKEY_CURRENT_USER, UNINSTALL_KEY, None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut key, None);
        if made != ERROR_SUCCESS {
            return Err(format!("the list of apps: error {}", made.0));
        }
        let mut failed = None;
        for (name, text) in &texts {
            let set = RegSetValueExW(key, *name, None, REG_SZ, Some(&wide(text)));
            failed = failed.or((set != ERROR_SUCCESS).then_some(set.0));
        }
        for (name, number) in numbers {
            let set = RegSetValueExW(key, name, None, REG_DWORD, Some(&number.to_le_bytes()));
            failed = failed.or((set != ERROR_SUCCESS).then_some(set.0));
        }
        let _ = RegCloseKey(key);
        match failed {
            Some(code) => Err(format!("the list of apps: error {code}")),
            None => Ok(()),
        }
    }
}

/// Where the list of apps says SKANPro is, if it says.
pub fn registered_folder() -> Option<PathBuf> {
    let mut text = vec![0u16; 32768];
    let mut size = (text.len() * 2) as u32;
    // SAFETY: the buffer is as long as `size` says, in bytes.
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, UNINSTALL_KEY, w!("InstallLocation"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) };
    if read != ERROR_SUCCESS {
        return None;
    }
    let text = String::from_utf16_lossy(&text[..text.iter().position(|c| *c == 0).unwrap_or(0)]);
    (!text.is_empty()).then(|| PathBuf::from(text))
}

/// Out of the list of apps, if the entry is the one of `dir`.
pub fn unregister_app(dir: &Path) {
    if registered_folder().is_some_and(|there| same_folder(&there, dir)) {
        // SAFETY: a plain call.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, UNINSTALL_KEY) };
    }
}

/// The version the list of apps shows, after an update of `dir`.
pub fn set_registered_version(dir: &Path, version: &str) {
    if !registered_folder().is_some_and(|there| same_folder(&there, dir)) {
        return;
    }
    // SAFETY: as in `register_app`.
    unsafe {
        let mut key = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, UNINSTALL_KEY, None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut key, None) == ERROR_SUCCESS {
            let _ = RegSetValueExW(key, w!("DisplayVersion"), None, REG_SZ, Some(&wide(version)));
            let _ = RegCloseKey(key);
        }
    }
}

/// Does a SKANPro run on the profile of this name (`instance::name`)? The
/// one that runs holds a mutex of that name (`single.rs`).
pub fn profile_in_use(name: &str) -> bool {
    // SAFETY: the handle, if any, is closed at once.
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(format!("Local\\{name}"))) {
            Ok(mutex) => {
                let _ = CloseHandle(mutex);
                true
            }
            Err(_) => false,
        }
    }
}

/// Removes `folder`, which holds the running program, once the program has
/// ended: Windows' command interpreter waits two seconds and deletes it. A
/// path the interpreter would read as more than a path is left alone.
pub fn delete_when_gone(folder: &Path) {
    let path = folder.to_string_lossy();
    if path.is_empty() || path.contains(['"', '%', '^', '&', '|', '<', '>', '!']) {
        return;
    }
    let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    let _ = std::process::Command::new(system.join("System32").join("cmd.exe"))
        .raw_arg(format!("/d /c ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{path}\""))
        // Not in the folder it removes: a folder that is some program's
        // current folder cannot be removed, and the caller may stand in it
        // (run 26 left the remover's copy behind so).
        .current_dir(&system)
        .creation_flags(NO_WINDOW)
        .spawn();
}
