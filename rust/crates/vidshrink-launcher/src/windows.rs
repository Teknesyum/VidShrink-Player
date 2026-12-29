use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::ptr::null_mut;
use std::thread::sleep;
use std::time::Duration;

use vidshrink_core::engine::codec::HostPlatform;
use vidshrink_core::update::{architecture, names};
use vidshrink_update::handover::{commit_launcher, incoming, pending_launcher, resume_copy};
use vidshrink_update::install::{APPLIED_MARKER, LAUNCHER_VERSION_MARKER};
use vidshrink_update::launch::{
    APP_EXECUTABLE, COMMIT_ARGUMENT, INSTALL_ON_EXIT_ARGUMENT, LAUNCHER_EXECUTABLE,
    MAINTENANCE_ARGUMENT, UPDATE_NOW_ARGUMENT, has_pending, start_app, tools_folder,
};
use vidshrink_update::leftovers::remove_dropped;
use vidshrink_update::lock::SHARED_MUTEX;
use vidshrink_update::run::{Job, MANUAL, Ran, update};
use vidshrink_update::store::{APP_VERSION_MARKER, read_marker, write_marker};
use vidshrink_update::{FolderGate, Folders, Install, Recovery, Source, gate, recover};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};

const CAPTION: &str = "VidShrink Player";
const EXIT_WAIT: Duration = Duration::from_secs(30);
const GATE_WAIT: Duration = Duration::from_secs(120);
const ERROR_MARKER: &str = ".bakim-hatasi";
const DELAY_VARIABLE: &str = "VIDSHRINK_BAKIM_GECIKMESI_MS";
const DISABLED_VARIABLE: &str = "VIDSHRINK_UPDATE_DISABLED";
const REHEARSAL_VARIABLE: &str = "VIDSHRINK_UPDATE_PROVA";
const SOURCE_VARIABLE: &str = "VIDSHRINK_UPDATE_SOURCE";
const VERSION: Option<&str> = option_env!("VIDSHRINK_RELEASE_VERSION");

pub fn main() -> i32 {
    let Some(base) = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    else {
        return 1;
    };
    let install = Install {
        app: base.join("app"),
        base,
    };
    let mut arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let command = arguments.first().and_then(|a| a.to_str()).unwrap_or("");
    let caller = arguments
        .get(1)
        .and_then(|a| a.to_str())
        .and_then(|a| a.trim().parse().ok());
    match command {
        COMMIT_ARGUMENT => return commit(&install.base, caller),
        INSTALL_ON_EXIT_ARGUMENT => {
            wait_for(caller);
            let previous = version_of(&install.app);
            force_update(&install);
            maintain(&install, previous.as_deref());
            return 0;
        }
        _ => {}
    }
    let update_now = command == UPDATE_NOW_ARGUMENT;
    let maintenance = command == MAINTENANCE_ARGUMENT;
    if update_now {
        wait_for(caller);
        arguments.clear();
    }

    let executable = install.app.join(APP_EXECUTABLE);
    if !executable.is_file() {
        alert(&format!(
            "VidShrink uygulaması bulunamadı:\r\n{}\r\n\r\nKurulumu yeniden çalıştırın:\r\n{}",
            executable.display(),
            names::install_command(HostPlatform::Windows)
        ));
        return 1;
    }
    let previous = version_of(&install.app);
    if maintenance {
        maintain(&install, previous.as_deref());
        return 0;
    }
    let pending = has_pending(&install.app);
    let opens_file = arguments.first().is_some_and(|a| Path::new(a).is_file());
    if pending {
        resume(&install.app);
    }
    if update_now {
        force_update(&install);
    }
    note_applied(&install.app, previous.as_deref());
    if (pending || !opens_file)
        && let Some(missing) = missing_tool(&install.base)
    {
        alert(&format!(
            "{missing} bulunamadı. VidShrink dönüştürme için FFmpeg'e ihtiyaç duyar.\r\n\r\n\
             Şu komutu çalıştırın:\r\n{}\r\n\r\nveya dosyayı şuraya koyun:\r\n{}",
            names::install_command(HostPlatform::Windows),
            tools_folder(&install.base).display()
        ));
        return 2;
    }
    let _ = FolderGate::take(&install.app, GATE_WAIT);
    if let Err(error) = start_app(&install, &arguments) {
        alert(&format!(
            "VidShrink açılamadı:\r\n{}\r\n\r\n{error}",
            executable.display()
        ));
        return 1;
    }
    maintain(&install, previous.as_deref());
    0
}

fn commit(base: &Path, caller: Option<u32>) -> i32 {
    if !matches!(pending_launcher(base), Ok(Some(_))) {
        return 3;
    }
    wait_for(caller);
    match commit_launcher(base, EXIT_WAIT) {
        Ok(true) => 0,
        _ => 3,
    }
}

fn wait_for(caller: Option<u32>) {
    if let Some(process) = caller {
        gate::wait_for_exit(process, EXIT_WAIT);
    }
}

fn version_of(app: &Path) -> Option<String> {
    read_marker(&app.join(APP_VERSION_MARKER)).ok().flatten()
}

fn resume(app: &Path) {
    drop(FolderGate::take(app, GATE_WAIT));
    if !has_pending(app) {
        return;
    }
    let result = match FolderGate::take_vacant(app, GATE_WAIT) {
        Ok(Some(_gate)) => {
            delay();
            finish_pending(app)
        }
        Ok(None) => Err(io::Error::other("uygulama klasörü boşalmadı")),
        Err(error) => Err(error),
    };
    note_error(app, result.err().map(|e| e.to_string()));
}

fn finish_pending(app: &Path) -> io::Result<()> {
    if recover(app) == Recovery::Stuck {
        return Err(io::Error::other("yarım kalan güncelleme geri alınamadı"));
    }
    resume_copy(app).map(drop)
}

fn force_update(install: &Install) {
    if is_on(DISABLED_VARIABLE) {
        return;
    }
    let Some(folders) = Folders::locate(&install.app) else {
        return;
    };
    let source = match env::var_os(SOURCE_VARIABLE).filter(|v| !v.is_empty()) {
        Some(folder) => Source::Folder(folder.into()),
        None => Source::from_environment(),
    };
    let decision = architecture::decide(&[Some(env::consts::ARCH)], true);
    let job = Job {
        install,
        rid: &names::rid(HostPlatform::Windows, decision.architecture),
        source: &source,
        health: &folders.health_file(),
        mutex: SHARED_MUTEX,
        rehearse: is_on(REHEARSAL_VARIABLE),
    };
    match update(&job, MANUAL) {
        Ok(Ran::Installed(_)) => note_error(&install.app, None),
        Ok(_) => {}
        Err(error) => note_error(&install.app, Some(error.to_string())),
    }
}

fn maintain(install: &Install, previous: Option<&str>) {
    delay();
    note_applied(&install.app, previous);
    let marker = install.base.join(LAUNCHER_VERSION_MARKER);
    if let Some(version) = VERSION
        && matches!(read_marker(&marker), Ok(None))
    {
        let _ = write_marker(&marker, version);
    }
    install.sweep_retired();
    let _ = remove_dropped(&install.app);
    let new = incoming(&install.base, LAUNCHER_EXECUTABLE);
    if matches!(pending_launcher(&install.base), Ok(Some(_))) && new.is_file() {
        let _ = Command::new(new)
            .current_dir(&install.base)
            .arg(COMMIT_ARGUMENT)
            .arg(std::process::id().to_string())
            .spawn();
    }
}

fn note_applied(app: &Path, previous: Option<&str>) {
    if let (Some(previous), Some(current)) = (previous, version_of(app))
        && previous != current
    {
        let _ = fs::write(app.join(APPLIED_MARKER), current);
    }
}

fn note_error(app: &Path, reason: Option<String>) {
    let marker = app.join(ERROR_MARKER);
    let _ = match reason {
        Some(reason) => fs::write(marker, reason),
        None => fs::remove_file(marker),
    };
}

fn delay() {
    if let Some(wait) = env::var(DELAY_VARIABLE)
        .ok()
        .and_then(|v| v.trim().parse().ok())
    {
        sleep(Duration::from_millis(wait));
    }
}

fn is_on(variable: &str) -> bool {
    env::var_os(variable).is_some_and(|v| v == "1")
}

fn missing_tool(base: &Path) -> Option<&'static str> {
    let path = env::var_os("PATH").unwrap_or_default();
    ["ffmpeg.exe", "ffprobe.exe"].into_iter().find(|name| {
        !tools_folder(base).join(name).is_file()
            && !env::split_paths(&path).any(|folder| folder.join(name).is_file())
    })
}

fn alert(message: &str) {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (message, caption) = (wide(message), wide(CAPTION));
    // SAFETY: iki metin de sıfırla biter ve çağrı boyunca canlıdır.
    unsafe { MessageBoxW(null_mut(), message.as_ptr(), caption.as_ptr(), MB_ICONERROR) };
}
