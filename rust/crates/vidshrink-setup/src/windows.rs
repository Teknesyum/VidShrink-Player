use std::env;
use std::fs;
use std::io::{self, BufRead, IsTerminal};
use std::path::{Path, PathBuf, absolute};
use std::ptr::null_mut;
use std::sync::Arc;
use std::time::Instant;

use vidshrink_core::setup::identity::{FOLDER, NAME, SETUP};
use vidshrink_core::setup::panel::REHEARSAL_VARIABLE;
use vidshrink_core::setup::{
    Arguments, Bundle, ClassesRoot, Request, Texts, arguments, paths, uninstall as entry,
};
use vidshrink_setup::runner::unique;
use vidshrink_setup::{Options, Result, install, panel, system, uninstall};
use windows_sys::Win32::System::Console::{
    CONSOLE_SCREEN_BUFFER_INFO, FOREGROUND_BLUE, FOREGROUND_GREEN, FOREGROUND_INTENSITY,
    FOREGROUND_RED, GetConsoleProcessList, GetConsoleScreenBufferInfo, GetConsoleWindow,
    GetStdHandle, STD_OUTPUT_HANDLE, SetConsoleOutputCP, SetConsoleTextAttribute,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, IsWindowVisible, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONQUESTION, MB_OK, MB_YESNO,
    MessageBoxW, SW_HIDE, ShowWindow,
};

const UTF8: u32 = 65001;
const CYAN: u16 = FOREGROUND_GREEN | FOREGROUND_BLUE | FOREGROUND_INTENSITY;
const RED: u16 = FOREGROUND_RED | FOREGROUND_INTENSITY;

pub fn main() -> i32 {
    // SAFETY: tampon bildirilen boydadır; öbür çağrı işaretçi almaz.
    let own_console = unsafe {
        SetConsoleOutputCP(UTF8);
        GetConsoleProcessList([0u32; 2].as_mut_ptr(), 2) == 1
    };
    let language = system::ui_language();
    let process = env::current_exe().unwrap_or_default();
    if entry::is_root_uninstaller(&process.to_string_lossy()) {
        if own_console {
            hide_console();
        }
        return relay(&process, Texts::resolve("auto", &language));
    }
    let args: Vec<String> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let silent = arguments::is_silent(&args);
    if silent && own_console {
        hide_console();
    }
    let texts = Texts::new(&language);
    match run(&args, texts, &process, own_console) {
        Ok(code) => code,
        Err(e) => {
            colored(&e.to_string(), RED);
            if !silent && own_console && console_visible() && io::stdin().is_terminal() {
                println!("{}", texts.get("setup.console.press-enter"));
                let _ = io::stdin().lock().read_line(&mut String::new());
            }
            1
        }
    }
}

fn run(args: &[String], texts: Texts, process: &Path, own_console: bool) -> Result<i32> {
    let arguments = match arguments::parse(args, texts)? {
        Request::Help => {
            println!("{}", texts.get("setup.help"));
            return Ok(0);
        }
        Request::Run(arguments) => arguments,
    };
    let options = options(&arguments, texts, process)?;
    if arguments::use_panel(args) {
        return Ok(open_panel(options, own_console));
    }
    let host = system::host(
        Box::new(|line| colored(line, CYAN)),
        Box::new(|_, _, _| {}),
        Texts::resolve(&options.language, &system::ui_language()),
        false,
    )?;
    let clock = Instant::now();
    if arguments.uninstall {
        uninstall(&options, &host)?;
    } else {
        let installed = install(&options, &host)?;
        if arguments.timings {
            for (name, milliseconds) in installed.steps {
                println!("sure {name} {milliseconds}");
            }
        }
    }
    if arguments.timings {
        println!("sure toplam {}", clock.elapsed().as_millis());
    }
    Ok(0)
}

fn open_panel(options: Options, own_console: bool) -> i32 {
    let rehearsal = env::var(REHEARSAL_VARIABLE).is_ok_and(|value| !value.trim().is_empty());
    let options = if rehearsal {
        let scratch = env::temp_dir().join(format!("vidshrink-prova-{}", &unique()[..8]));
        panel::rehearse(options, &scratch.to_string_lossy())
    } else {
        options
    };
    let texts = Texts::resolve(&options.language, &system::ui_language());
    if own_console {
        hide_console();
    }
    let create = move |log, step| system::host(log, step, texts, rehearsal);
    panel::run(options, rehearsal, texts, Arc::new(create))
}

fn options(arguments: &Arguments, texts: Texts, process: &Path) -> Result<Options> {
    let local = system::local_app_data()?.to_string_lossy().into_owned();
    let full = |path: &Option<String>| path.as_ref().map(absolute).transpose();
    let mut options = Options {
        install_root: arguments
            .install_root
            .clone()
            .unwrap_or_else(|| paths::default_root(&local)),
        local_app_data: local,
        work_root: env::temp_dir(),
        classes: ClassesRoot::parse(&arguments.registry_root)?,
        language: arguments.language.clone(),
        skip_shortcuts: arguments.skip_shortcuts,
        no_launch: arguments.no_launch || arguments.silent,
        shortcut_folder: full(&arguments.shortcut_folder)?,
        asset_source: full(&arguments.asset_source)?,
        tag: arguments.tag.clone(),
        download_ffmpeg: arguments.download_ffmpeg,
        offline_tools: None,
        offline_rid: None,
        pins: None,
        register_uninstall: true,
        add_to_path: arguments.add_to_path,
        remove_settings: arguments.remove_settings,
        settings_folder: Some(system::roaming_app_data()?.join(FOLDER)),
    };
    let folder = process.parent().unwrap_or(Path::new("."));
    let marker = folder.join(arguments::OFFLINE_MARKER);
    if !arguments.uninstall
        && options.asset_source.is_none()
        && options.tag.is_none()
        && marker.is_file()
    {
        let bundle = Bundle::parse(&fs::read_to_string(&marker)?)
            .ok_or_else(|| texts.with("setup.offline.marker-broken", &[&marker.display()]))?;
        options.asset_source = Some(folder.to_owned());
        options.offline_tools = Some(folder.join(arguments::OFFLINE_TOOLS));
        options.offline_rid = Some(bundle.rid);
        options.tag = Some(bundle.tag);
    }
    Ok(options)
}

fn relay(process: &Path, texts: Texts) -> i32 {
    let attempt = || -> Result<i32> {
        let root = process.parent().unwrap_or(process).to_string_lossy();
        let local = system::local_app_data()?.to_string_lossy().into_owned();
        if !paths::under_programs(&root, &local) {
            let text = texts.with("setup.uninstall.outside-programs", &[&root]);
            message(&text, MB_OK | MB_ICONERROR);
            return Ok(1);
        }
        let style = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2;
        if message(&texts.get("setup.uninstaller.confirm"), style) != IDYES {
            return Ok(0);
        }
        let mut target = PathBuf::from(entry::setup_copy(&local));
        if !target.is_file() {
            let folder = env::temp_dir().join(format!("vidshrink-uninstall-{}", &unique()[..8]));
            fs::create_dir_all(&folder)?;
            target = folder.join(SETUP);
            fs::copy(process, &target)?;
        }
        system::execute(&target, &entry::arguments(&root))?;
        Ok(0)
    };
    attempt().unwrap_or_else(|e| {
        message(&e.to_string(), MB_OK | MB_ICONERROR);
        1
    })
}

fn message(text: &str, style: u32) -> i32 {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    // SAFETY: iki metin de sıfırla biter ve çağrı boyunca canlıdır.
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(NAME).as_ptr(), style) }
}

fn hide_console() {
    // SAFETY: pencere yoksa çağrı etkisizdir.
    unsafe { ShowWindow(GetConsoleWindow(), SW_HIDE) };
}

fn console_visible() -> bool {
    // SAFETY: geçersiz pencere için çağrı sıfır döner.
    unsafe { IsWindowVisible(GetConsoleWindow()) != 0 }
}

fn colored(text: &str, color: u16) {
    // SAFETY: yapı sıfırdan geçerlidir; konsol değilse çağrılar yalnız başarısız döner.
    unsafe {
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut state: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
        let console = GetConsoleScreenBufferInfo(output, &mut state) != 0;
        if console {
            SetConsoleTextAttribute(output, color);
        }
        println!("{text}");
        if console {
            SetConsoleTextAttribute(output, state.wAttributes);
        }
    }
}
