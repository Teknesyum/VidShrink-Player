use std::env;
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::thread;

use vidshrink_core::setup::identity::SHELL_PACKAGE;
use vidshrink_core::setup::{Registry, Texts, paths};
use vidshrink_core::update::architecture::decide;
use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Globalization::{GetUserDefaultLocaleName, GetUserDefaultUILanguage};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::SystemInformation::{
    IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64, IMAGE_FILE_MACHINE_I386, OSVERSIONINFOW,
};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, GetCurrentProcess, IsWow64Process2};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, FOLDERID_RoamingAppData,
    SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHGetKnownFolderPath, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_SHOWNORMAL, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows_sys::core::GUID;

use crate::host::{Log, ShellPackage, Shortcuts, Step};
use crate::registry::{UserRegistry, wide};
use crate::shortcuts::ShellShortcuts;
use crate::{Host, Result, SetupError, locked, process};

const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
const FIRST_WINDOWS11_BUILD: u32 = 22000;
const LOCALE_CHARS: usize = 85;
const PRIMARY_LANGUAGE: u16 = 0x3ff;
const TURKISH: u16 = 0x1f;
const BROADCAST_WAIT: u32 = 5000;
const SHELL_EXECUTE_OK: usize = 32;

fn known(folder: &GUID) -> Option<PathBuf> {
    let mut text = null_mut();
    // SAFETY: kimlik canlıdır; dönen metin kopyalanıp aşağıda bir kez bırakılır.
    unsafe {
        let code = SHGetKnownFolderPath(folder, 0, null_mut(), &mut text);
        let found = (code >= 0 && !text.is_null()).then(|| {
            let length = (0..).take_while(|&i| *text.add(i) != 0).count();
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(
                text, length,
            )))
        });
        CoTaskMemFree(text.cast());
        found
    }
}

fn required(folder: &GUID) -> Result<PathBuf> {
    known(folder).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound).into())
}

pub fn local_app_data() -> Result<PathBuf> {
    match env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        Some(value) => Ok(value.into()),
        None => required(&FOLDERID_LocalAppData),
    }
}

pub fn roaming_app_data() -> Result<PathBuf> {
    required(&FOLDERID_RoamingAppData)
}

pub fn shortcut_folders() -> (Option<PathBuf>, Option<PathBuf>) {
    (known(&FOLDERID_Desktop), known(&FOLDERID_Programs))
}

pub fn ui_language() -> String {
    let mut buffer = [0u16; LOCALE_CHARS];
    // SAFETY: tampon bildirilen boydadır.
    let length = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), LOCALE_CHARS as i32) };
    if length > 1 {
        return String::from_utf16_lossy(&buffer[..length as usize - 1]);
    }
    // SAFETY: çağrı değer almaz.
    let language = unsafe { GetUserDefaultUILanguage() } & PRIMARY_LANGUAGE;
    if language == TURKISH { "tr" } else { "en" }.to_owned()
}

pub fn windows_build() -> u32 {
    // SAFETY: yapı sıfırdan geçerlidir ve boyu çağrıdan önce yazılır.
    unsafe {
        let mut version: OSVERSIONINFOW = std::mem::zeroed();
        version.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
        if RtlGetVersion(&mut version) < 0 {
            return 0;
        }
        version.dwBuildNumber
    }
}

pub fn find_tool(name: &str) -> Option<PathBuf> {
    let file = format!("{name}.exe");
    let search = env::var_os("PATH").unwrap_or_default();
    let links = local_app_data()
        .ok()
        .map(|local| local.join("Microsoft").join("WinGet").join("Links"));
    env::split_paths(&search)
        .filter(|folder| !folder.as_os_str().is_empty())
        .chain(links)
        .map(|folder| folder.join(&file))
        .find(|candidate| candidate.is_file())
}

pub fn execute(target: &Path, arguments: &str) -> io::Result<()> {
    let file: Vec<u16> = target.as_os_str().encode_wide().chain([0]).collect();
    let folder: Option<Vec<u16>> = target
        .parent()
        .map(|folder| folder.as_os_str().encode_wide().chain([0]).collect());
    // SAFETY: bütün metinler sıfırla biter ve çağrı boyunca canlıdır.
    let code = unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            file.as_ptr(),
            wide(arguments).as_ptr(),
            folder.as_ref().map_or(null(), |folder| folder.as_ptr()),
            SW_SHOWNORMAL,
        )
    } as usize;
    if code <= SHELL_EXECUTE_OK {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn association_changed() {
    // SAFETY: bu olay işaretçi istemez.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
}

fn environment_changed() {
    let area = wide("Environment");
    // SAFETY: metin çağrı boyunca canlıdır; çağrı süre sınırlıdır.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            area.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            BROADCAST_WAIT,
            null_mut(),
        )
    };
}

struct PowerShellPackage {
    texts: Texts,
}

impl PowerShellPackage {
    fn invoke(&self, command: &str) -> Result<bool> {
        let system = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let shell = Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let output = Command::new(shell)
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy"])
            .args(["Bypass", "-Command", command])
            .env_remove("PSModulePath")
            .stdin(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|_| SetupError::from(self.texts.get("setup.powershell.start-failed")))?;
        Ok(output.status.success())
    }
}

fn quote(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

impl ShellPackage for PowerShellPackage {
    fn registered(&self) -> bool {
        let prefix = format!("{SHELL_PACKAGE}_");
        UserRegistry
            .subkeys(PACKAGES)
            .iter()
            .any(|name| paths::starts_with(name, &prefix))
    }

    fn remove(&self) -> Result<()> {
        let command = format!(
            "Get-AppxPackage -Name '{SHELL_PACKAGE}' | Remove-AppxPackage -ErrorAction Stop"
        );
        if self.invoke(&command)? {
            return Ok(());
        }
        Err(self.texts.get("setup.shell.package-remove-failed").into())
    }

    fn register(&self, manifest: &Path, location: &Path) -> bool {
        let command = format!(
            "Add-AppxPackage -Register '{}' -ExternalLocation '{}' -ErrorAction Stop",
            quote(manifest),
            quote(location)
        );
        self.invoke(&command).unwrap_or(false)
    }
}

fn native_machine() -> Option<&'static str> {
    let (mut process, mut native) = (0, 0);
    // SAFETY: Sözde süreç tutamacı kapatılmaz, iki çıktı da yerel değişkenlere yazılır.
    let read = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) };
    match native {
        _ if read == 0 => None,
        IMAGE_FILE_MACHINE_ARM64 => Some("arm64"),
        IMAGE_FILE_MACHINE_AMD64 => Some("x64"),
        IMAGE_FILE_MACHINE_I386 => Some("x86"),
        _ => None,
    }
}

pub fn host(log: Box<Log>, step: Box<Step>, texts: Texts, rehearsal: bool) -> Result<Host> {
    let process = env::current_exe()?;
    let machine = ["PROCESSOR_ARCHITEW6432", "PROCESSOR_ARCHITECTURE"].map(|n| env::var(n).ok());
    let architecture = decide(
        &[
            native_machine(),
            machine[0].as_deref(),
            machine[1].as_deref(),
            Some(env::consts::ARCH),
        ],
        true,
    );
    Ok(Host {
        log,
        step,
        registry: Box::new(UserRegistry),
        holders: Box::new(process::holders),
        delay: Box::new(thread::sleep),
        find_tool: Box::new(find_tool),
        shortcuts: (!rehearsal).then(|| Box::new(ShellShortcuts { texts }) as Box<dyn Shortcuts>),
        package: (!rehearsal)
            .then(|| Box::new(PowerShellPackage { texts }) as Box<dyn ShellPackage>),
        windows11: windows_build() >= FIRST_WINDOWS11_BUILD,
        ui_language: ui_language(),
        architecture,
        launch: Box::new(|path| {
            let _ = execute(path, "");
        }),
        association_changed: Box::new(association_changed),
        environment_changed: Box::new(environment_changed),
        process: process.to_string_lossy().into_owned(),
        setup_executable: (!rehearsal).then_some(process),
        desktop: required(&FOLDERID_Desktop)?,
        programs: required(&FOLDERID_Programs)?,
        holder_wait: locked::HOLDER_WAIT,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn makinenin_kendi_mimarisi_okunur() {
        let expected = if cfg!(target_arch = "aarch64") {
            &["arm64"][..]
        } else {
            &["x64", "arm64"][..]
        };
        assert!(expected.contains(&super::native_machine().unwrap()));
    }
}
