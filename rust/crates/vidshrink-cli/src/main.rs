use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf, absolute};
use std::process::ExitCode;
use std::time::Instant;

use vidshrink_cli::completion;
use vidshrink_cli::convert::{self, ConvertRequest};
use vidshrink_cli::edit::{self, EditRequest};
use vidshrink_cli::external;
use vidshrink_cli::profiles::{self, ProfilesRequest};
use vidshrink_cli::record::{self, CliRecordRequest, RecordMachine, RecordSettings, Recorded};
use vidshrink_cli::remote::{self, RemoteRequest};
use vidshrink_cli::report::{PlanReport, vmaf_text, vmaf_window, with_result};
use vidshrink_cli::watch::{self, WatchRequest};
use vidshrink_cli::{
    CropMode, Request, USAGE, carried_output, exit, exit_code, parse, unique_output,
};
use vidshrink_core::MediaInfo;
use vidshrink_core::edit::export::EditExportSettings;
use vidshrink_core::engine::arguments::{self, BuildContext, Pass};
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::codec::HostPlatform;
use vidshrink_core::engine::conversion::{self, ConversionContext, ConversionPlan};
use vidshrink_core::engine::crop;
use vidshrink_core::engine::filters;
use vidshrink_core::engine::plan::EncodeMode;
use vidshrink_core::engine::plan::EncoderAvailability;
use vidshrink_core::engine::retry::megabytes;
use vidshrink_core::engine::streams::{OutputContainer, extension_of};
use vidshrink_core::engine::watch::{
    STATE_FILE_NAME, WatchEnd, WatchFolder, WatchOptions, WatchOutcome,
};
use vidshrink_core::media::ImageSequence;
use vidshrink_core::naming::NameDate;
use vidshrink_core::sayi::{bicim, yuvarla};
use vidshrink_ffmpeg::attempts::{EncodeError, EncodeJob};
use vidshrink_ffmpeg::capabilities::{Capabilities, NULL_SINK};
use vidshrink_ffmpeg::command::EncodeProgress;
use vidshrink_ffmpeg::convert::writes_folder;
use vidshrink_ffmpeg::disk::{free_bytes, has_enough_space, required_bytes};
use vidshrink_ffmpeg::edit_batch::{
    EditDeliveryError, check_output, check_reverse, default_output, open_project,
};
use vidshrink_ffmpeg::edit_export::EditExport;
use vidshrink_ffmpeg::ffprobe::find_foreign_audio;
use vidshrink_ffmpeg::measure::{MeasureStage, Meter, scene_seconds};
use vidshrink_ffmpeg::preset_files;
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::quality;
use vidshrink_ffmpeg::runner::{RunOptions, Runner};
use vidshrink_ffmpeg::tools::{Cancel, Tools, run};
use vidshrink_ffmpeg::watch::{DiskHost, IGNORE_CASE, full_path, open_disk_state, same_folder};
use vidshrink_recorder::auto_plan::HARDWARE_CODECS;
use vidshrink_recorder::devices::CaptureDevices;
use vidshrink_recorder::ffmpeg::FfmpegBackend;
use vidshrink_recorder::session::{RecordOutcome, RecorderSession, State};
use vidshrink_update::paths::Folders;

const SAME_OUTPUT: &str = "çıktı, kaynak dosyanın kendisi olamaz";

enum Job {
    Shrink(Request),
    Convert(Box<ConvertRequest>),
    Edit(EditRequest),
    Record(CliRecordRequest),
    Remote(RemoteRequest),
    Watch(WatchRequest),
    Profiles(ProfilesRequest),
    Completion(completion::Shell),
    Log,
}

struct Shrunk {
    code: u8,
    output: Option<PathBuf>,
    error: Option<String>,
}

fn read(args: &[String]) -> Result<Job, String> {
    match args.first().map(String::as_str) {
        Some("donustur" | "convert") => {
            convert::parse(&args[1..]).map(|r| Job::Convert(Box::new(r)))
        }
        Some("teslim" | "export") => edit::parse(&args[1..]).map(Job::Edit),
        Some("kaydet" | "record") => record::parse(&args[1..]).map(Job::Record),
        Some("denetim" | "control") => remote::parse(&args[1..]).map(Job::Remote),
        Some("--gunluk" | "--log" | "gunluk") => Ok(Job::Log),
        Some("profiller" | "presets" | "--profiller" | "--presets") => {
            profiles::parse(&args[1..]).map(Job::Profiles)
        }
        Some("tamamlama" | "completion") => completion::parse(&args[1..]).map(Job::Completion),
        Some("izle" | "watch") => watch::parse(&args[1..]).map(Job::Watch),
        _ => parse(args).map(Job::Shrink),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [only] = args.as_slice()
        && ["-v", "--surum", "surum", "--version", "version"].contains(&only.as_str())
    {
        println!("vidshrink {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::from(exit::IN_BAND);
    }
    if args.is_empty()
        || ["yardim", "help"].contains(&args[0].as_str())
        || args
            .iter()
            .any(|a| a == "--yardim" || a == "--help" || a == "-h")
    {
        print!("{USAGE}");
        return ExitCode::from(exit::IN_BAND);
    }
    let request = match read(&args) {
        Ok(request) => request,
        Err(message) => {
            eprintln!("{message}\n\n{USAGE}");
            return ExitCode::from(exit::USAGE);
        }
    };
    let cancel = Cancel::default();
    let on_signal = cancel.clone();
    if let Err(error) = ctrlc::set_handler(move || on_signal.cancel()) {
        eprintln!("Ctrl+C dinlenemiyor: {error}");
    }
    let outcome = match &request {
        Job::Shrink(request) => shrink(request, None, &cancel).map(|s| s.code),
        Job::Convert(request) => convert_file(request, &cancel),
        Job::Edit(request) => deliver(request, &cancel),
        Job::Remote(request) => Ok(control_window(request)),
        Job::Record(request) => record_screen(request, &cancel),
        Job::Watch(request) => watch_folder(request, &cancel),
        Job::Profiles(request) => show_profiles(request),
        Job::Completion(shell) => {
            print!("{}", completion::script(*shell));
            Ok(exit::IN_BAND)
        }
        Job::Log => Ok(show_log()),
    };
    let code = outcome.unwrap_or_else(|message| {
        if cancel.is_canceled() {
            eprintln!("iptal edildi");
            exit::CANCELED
        } else {
            eprintln!("hata: {message}");
            exit::ERROR
        }
    });
    ExitCode::from(code)
}

fn settings_file() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    Some(Folders::locate(executable.parent()?)?.settings_file())
}

fn settings_folder() -> Option<PathBuf> {
    settings_file()?.parent().map(Path::to_path_buf)
}

fn log_folder() -> Option<PathBuf> {
    Some(vidshrink_ffmpeg::diagnostic_log::folder(&settings_file()?))
}

fn show_profiles(request: &ProfilesRequest) -> Result<u8, String> {
    let user = settings_folder()
        .map(|folder| preset_files::load_user(&folder))
        .transpose()
        .map_err(|e| {
            format!(
                "kendi profilleriniz okunamadı: {}",
                profiles::store_message(&e)
            )
        })?
        .unwrap_or_default();
    let Some(path) = &request.export else {
        print!("{}", profiles::listing(&user));
        return Ok(exit::IN_BAND);
    };
    match profiles::select_export(&user, &request.ids) {
        Ok(list) => {
            preset_files::export(path, &list)
                .map_err(|e| format!("{} yazılamadı: {e}", path.display()))?;
            println!("{} profil yazıldı: {}", list.len(), path.display());
            Ok(exit::IN_BAND)
        }
        Err(message) => {
            eprintln!("{message}");
            Ok(exit::USAGE)
        }
    }
}

fn show_log() -> u8 {
    let text = log_folder().map_or_else(String::new, |folder| {
        vidshrink_ffmpeg::diagnostic_log::read(&folder)
    });
    if text.is_empty() {
        println!("Günlük boş: henüz kaydedilmiş bir koşum yok.");
    } else {
        print!("{text}");
    }
    exit::IN_BAND
}

fn show(progress: &EncodeProgress) {
    let left = progress
        .remaining
        .map_or(String::new(), |r| format!(", kalan {} sn", r.as_secs()));
    eprint!(
        "\r\x1b[K{} %{}{left}",
        progress.stage,
        bicim(progress.fraction * 100.0, "0")
    );
    let _ = std::io::stderr().flush();
}

fn output_path(
    request: &Request,
    input: &Path,
    folder: Option<&Path>,
    container: OutputContainer,
) -> std::io::Result<PathBuf> {
    let beside = match (folder, input.file_name()) {
        (Some(folder), Some(name)) => folder.join(name),
        _ => input.to_path_buf(),
    };
    match &request.output {
        Some(path) => Ok(carried_output(&absolute(path)?, container)),
        None => Ok(unique_output(
            &beside,
            "_shrunk",
            extension_of(container),
            Path::exists,
        )),
    }
}

fn same_file(input: &Path, output: &Path) -> bool {
    let same = matches!(
        (input.canonicalize(), output.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    same || input == output
}

fn convert_arguments(
    info: &MediaInfo,
    plan: &ConversionPlan,
    output: &Path,
    capabilities: &Capabilities,
) -> Result<Vec<String>, String> {
    let target = if writes_folder(plan) {
        let stem = output.file_name().unwrap_or_default().to_string_lossy();
        let folder = ImageSequence::escape(&output.to_string_lossy());
        Path::new(&folder).join(conversion::sequence_output_name(&stem, &plan.container))
    } else {
        output.to_path_buf()
    };
    let context = ConversionContext {
        palette: plan.gif().then_some("palette.png"),
        availability: Some(capabilities),
        pass: 0,
        pass_log: None,
        null_sink: NULL_SINK,
    };
    conversion::build(info, plan, &target.to_string_lossy(), context).map_err(|e| e.to_string())
}

fn convert_file(request: &ConvertRequest, cancel: &Cancel) -> Result<u8, String> {
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let input = absolute(&request.input).map_err(|e| e.to_string())?;
    let info = probe_media(&tools, &input, false, cancel).map_err(|e| e.to_string())?;
    let mut plan = match request.plan_for(&info) {
        Ok(plan) => plan,
        Err(message) => {
            eprintln!("{message}");
            return Ok(exit::USAGE);
        }
    };
    if let Some(cover) = &plan.cover_path {
        let path = absolute(cover).map_err(|e| e.to_string())?;
        if !path.is_file() {
            return Err(format!("kapak resmi bulunamadı: {}", path.display()));
        }
        plan.cover_path = Some(path.to_string_lossy().into_owned());
    }
    let capabilities = Capabilities::load(&tools, cancel).map_err(|e| e.to_string())?;
    if !conversion::container_available(&plan.container, Some(&capabilities)) {
        return Err(format!("bu ffmpeg {} yazamıyor", plan.container));
    }
    let errors = conversion::validate(&info, &plan);
    if !errors.is_empty() {
        for error in errors {
            eprintln!("bu seçimle dönüştürülemez: {error}");
        }
        return Ok(exit::USAGE);
    }
    let output = match &request.output {
        Some(path) => absolute(path).map_err(|e| e.to_string())?,
        None if writes_folder(&plan) => convert::sequence_folder(&input, Path::exists),
        None => unique_output(&input, "_converted", &plan.container, Path::exists),
    };
    if same_file(&input, &output) {
        eprintln!("{SAME_OUTPUT}");
        return Ok(exit::USAGE);
    }
    let arguments = if request.json {
        convert_arguments(&info, &plan, &output, &capabilities)?
    } else {
        Vec::new()
    };
    let terminal = std::io::stderr().is_terminal() && !request.json;
    let mut report = |progress: &EncodeProgress| {
        if terminal {
            show(progress);
        }
    };
    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    let started = Instant::now();
    let outcome = runner.convert(&info, &plan, &output, Some(&mut report));
    if terminal {
        eprint!("\r\x1b[K");
    }
    if request.json && !matches!(outcome, Err(EncodeError::Canceled)) {
        let output_mb = outcome.as_ref().ok().map(|bytes| megabytes(*bytes));
        println!(
            "{}",
            convert::result_json(
                &input,
                &output,
                &plan,
                &arguments,
                output_mb,
                started.elapsed()
            )
        );
    }
    let bytes = outcome.map_err(|e| e.to_string())?;
    if request.json {
        return Ok(exit::IN_BAND);
    }
    println!(
        "{} ({} MB)",
        output.display(),
        bicim(megabytes(bytes), "0.##")
    );
    Ok(exit::IN_BAND)
}

fn delivery_message(error: EditDeliveryError) -> String {
    match error {
        EditDeliveryError::Unreadable(path) => {
            format!("okunabilir bir düzenleyici projesi değil: {path}")
        }
        EditDeliveryError::Empty(path) => format!("projede teslim edilecek parça yok: {path}"),
        EditDeliveryError::Stale(path) => {
            format!("projenin bir kaynağı kaydedildikten sonra değişmiş ya da kaybolmuş: {path}")
        }
        EditDeliveryError::ReverseLimit {
            clips,
            limit_seconds,
        } => format!(
            "ters klip {clips} bellek sınırından ({}) uzun; kısaltın",
            edit::clock(limit_seconds)
        ),
        EditDeliveryError::SameOutput(_) => SAME_OUTPUT.to_owned(),
        EditDeliveryError::Export(error) => error.to_string(),
    }
}

fn control_window(request: &RemoteRequest) -> u8 {
    let reply = remote::send(request.command.clone());
    if request.json {
        println!("{}", reply.to_line());
    } else if !reply.ok {
        eprintln!("{}", remote::error_text(&reply));
    } else if let Some(status) = &reply.status {
        for line in remote::status_lines(status) {
            println!("{line}");
        }
    }
    if reply.ok { exit::IN_BAND } else { exit::ERROR }
}

fn videos_folder() -> Option<PathBuf> {
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let videos = PathBuf::from(std::env::var_os(home)?).join(if cfg!(target_os = "macos") {
        "Movies"
    } else {
        "Videos"
    });
    videos.is_dir().then_some(videos)
}

fn record_machine(
    saved: &RecordSettings,
    tools: &Tools,
    cancel: &Cancel,
) -> Result<RecordMachine, String> {
    let platform = HostPlatform::current();
    let mut machine = RecordMachine {
        platform,
        audio: Vec::new(),
        cameras: Vec::new(),
        encoders: Vec::new(),
        cores: std::thread::available_parallelism().map_or(1, |n| n.get() as i32),
        videos: videos_folder(),
    };
    if saved.needs_devices() {
        let backend = FfmpegBackend::new(tools.clone());
        let mut devices = CaptureDevices::default();
        let found = devices.list(platform, |probe| backend.probe(probe, cancel));
        machine.audio.clone_from(&found.audio);
        machine.cameras.clone_from(&found.video);
    }
    if !saved.manual {
        let capabilities = Capabilities::load(tools, cancel).map_err(|e| e.to_string())?;
        machine.encoders = HARDWARE_CODECS
            .into_iter()
            .filter(|codec| capabilities.works_as_encoder(codec))
            .map(str::to_owned)
            .collect();
    }
    Ok(machine)
}

fn local_date() -> NameDate {
    let now = jiff::Zoned::now();
    NameDate {
        year: i32::from(now.year()),
        month: now.month() as u8,
        day: now.day() as u8,
        hour: now.hour() as u8,
        minute: now.minute() as u8,
        second: now.second() as u8,
    }
}

fn capture(
    tools: Tools,
    plan: &record::RecordPlan,
    cancel: &Cancel,
) -> std::io::Result<(Recorded, Option<String>)> {
    let mut session = RecorderSession::start(
        FfmpegBackend::new(tools),
        plan.request.clone(),
        &plan.output,
    )?;
    let mut problem = None;
    while session.state() == State::Running && !cancel.is_canceled() {
        if let Err(error) = session.poll() {
            problem = Some(error.to_string());
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let result = session.finish()?;
    let interrupted = cfg!(unix) && cancel.is_canceled();
    let partial = match &result.outcome {
        RecordOutcome::Complete => false,
        RecordOutcome::Partial(exit) => !(interrupted && exit.code == 255),
    };
    let bytes: u64 = result
        .files
        .iter()
        .filter_map(|f| std::fs::metadata(f).ok())
        .map(|m| m.len())
        .sum();
    Ok((
        Recorded {
            files: result.files,
            partial,
            output_mb: megabytes(bytes),
        },
        problem,
    ))
}

fn record_screen(request: &CliRecordRequest, cancel: &Cancel) -> Result<u8, String> {
    let settings = match &request.settings {
        Some(file) if !file.is_file() => {
            return Err(format!(
                "kaydedici ayar dosyası bulunamadı: {}",
                file.display()
            ));
        }
        Some(file) => Some(file.clone()),
        None => settings_folder().map(|f| f.join(record::SETTINGS_FILE)),
    };
    let saved = RecordSettings::load(settings.as_deref());
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let machine = record_machine(&saved, &tools, cancel)?;
    if cancel.is_canceled() {
        return Err("iptal edildi".into());
    }
    let plan = match record::plan(request, &saved, &machine, local_date()) {
        Ok(plan) => plan,
        Err(message) => {
            eprintln!("{message}");
            return Ok(exit::USAGE);
        }
    };
    for note in &plan.notes {
        eprintln!("{note}");
    }
    if let Some(folder) = plan.output.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    if !request.json {
        eprintln!(
            "kayıt başladı: {}. Durdurmak için Ctrl+C.",
            plan.output.display()
        );
    }
    let started = Instant::now();
    let outcome = capture(tools, &plan, cancel);
    let elapsed = started.elapsed();
    let recorded = outcome.as_ref().ok().map(|(recorded, _)| recorded);
    if request.json {
        println!("{}", record::result_json(&plan, recorded, elapsed));
    } else if let Some(recorded) = recorded {
        for file in &recorded.files {
            println!("{}", file.display());
        }
        println!(
            "{} MB, {}",
            bicim(recorded.output_mb, "0.0"),
            edit::elapsed_text(elapsed)
        );
    }
    match outcome {
        Ok((recorded, problem)) => {
            if let Some(problem) = problem {
                eprintln!("hata: {problem}");
            }
            if recorded.partial {
                eprintln!("kayıt eksik bitti: dosyanın sonu kesik olabilir");
            }
            Ok(exit::IN_BAND)
        }
        Err(error) => {
            eprintln!("hata: {error}");
            Ok(exit::ERROR)
        }
    }
}

fn deliver(request: &EditRequest, cancel: &Cancel) -> Result<u8, String> {
    let project = absolute(&request.input).map_err(|e| e.to_string())?;
    if !project.is_file() {
        return Err(format!("dosya bulunamadı: {}", project.display()));
    }
    let project = project.to_string_lossy().into_owned();
    let mut job = open_project(&project).map_err(delivery_message)?;
    job.mode = request.mode.unwrap_or(job.mode);
    let output = match &request.output {
        Some(path) => absolute(path)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .into_owned(),
        None => default_output(&job),
    };
    if let Err(error) = check_output(&job, &project, &output) {
        eprintln!("{}", delivery_message(error));
        return Ok(exit::USAGE);
    }
    let output = Path::new(&output);
    if let Some(folder) = output.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let capabilities = Capabilities::load(&tools, cancel).map_err(|e| e.to_string())?;
    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    let settings = EditExportSettings::default();
    let export = EditExport {
        drop_metadata: request.drop_metadata,
        ..EditExport::of(&job, &settings)
    };
    let plan = runner
        .prepare_edit(&export, output)
        .map_err(|e| e.to_string())?;
    check_reverse(&plan).map_err(delivery_message)?;
    let terminal = std::io::stderr().is_terminal() && !request.json;
    let mut report = |progress: &EncodeProgress| {
        if terminal {
            show(progress);
        }
    };
    let started = Instant::now();
    let outcome = runner.export_edit(&plan, Some(&mut report));
    let elapsed = started.elapsed();
    if terminal {
        eprint!("\r\x1b[K");
    }
    if matches!(&outcome, Err(error) if error.is_canceled()) {
        return Err("iptal edildi".into());
    }
    let success = outcome.is_ok();
    let output_mb = std::fs::metadata(&plan.output_path)
        .ok()
        .filter(|_| success)
        .map(|file| megabytes(file.len()));
    if request.json {
        println!(
            "{}",
            edit::result_json(&project, &job, &plan, output_mb, success, elapsed)
        );
    }
    outcome.map_err(|e| e.to_string())?;
    if !request.json {
        println!(
            "{} ({} MB, kip {}, {})",
            plan.output_path,
            bicim(output_mb.unwrap_or_default(), "0.0"),
            edit::mode_name(plan.effective),
            edit::elapsed_text(elapsed)
        );
    }
    Ok(exit::IN_BAND)
}

fn watch_folder(request: &WatchRequest, cancel: &Cancel) -> Result<u8, String> {
    if let Err(message) = profiles::resolve(&request.shrink, settings_folder().as_deref()) {
        eprintln!("{message}");
        return Ok(exit::USAGE);
    }
    let folder = full_path(&request.folder).map_err(|e| e.to_string())?;
    let output = full_path(&request.output).map_err(|e| e.to_string())?;
    if !folder.is_dir() {
        return Err(format!("izlenecek klasör yok: {}", folder.display()));
    }
    if same_folder(&folder, &output).map_err(|e| e.to_string())? {
        eprintln!(
            "çıktı klasörü izlenen klasörden farklı olmalı; yoksa çıktılar yeniden küçültülür"
        );
        return Ok(exit::USAGE);
    }
    std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    let fallback = std::env::current_exe()
        .ok()
        .and_then(|exe| Folders::locate(exe.parent()?))
        .map(|folders| folders.settings_file().with_file_name("izle"));
    let state = open_disk_state(&folder, &output, fallback.as_deref())
        .map_err(|e| format!("durum dosyası okunamadı: {e}"))?;
    if let Some(backup) = &state.corrupt_backup {
        eprintln!("durum dosyası okunamadı; {backup} olarak saklandı, liste boş başlıyor");
    }
    if !state.writable {
        eprintln!("{}", watch::state_not_saved(&state.path, "-"));
    } else if Path::new(&state.path) != folder.join(STATE_FILE_NAME) {
        eprintln!("izlenen klasöre yazılamıyor; durum dosyası {}", state.path);
    }
    let options = WatchOptions {
        folder: folder.to_string_lossy().into_owned(),
        state_path: state.path,
        interval_ticks: request.interval_ticks,
        stable_ticks: request.interval_ticks,
        once: request.once,
        ignore_case: IGNORE_CASE,
    };
    let mut watcher = WatchFolder::new(options, state.state);
    eprintln!(
        "izleniyor: {} -> {}. Durdurmak için Ctrl+C.",
        folder.display(),
        output.display()
    );
    let end = watcher.run(
        &DiskHost { cancel },
        |path| {
            let file = Request {
                input: path.into(),
                ..request.shrink.clone()
            };
            let run = shrink(&file, Some(&output), cancel).unwrap_or_else(|message| Shrunk {
                code: exit::ERROR,
                output: None,
                error: Some(message),
            });
            WatchOutcome {
                exit_code: run.code.into(),
                success: matches!(
                    run.code,
                    exit::IN_BAND | exit::UNDER_BAND | exit::CEILING_EXCEEDED
                ),
                output: run.output.map(|p| p.to_string_lossy().into_owned()),
                error: run.error,
            }
        },
        &mut |event| eprintln!("{}", watch::message(&event)),
    );
    let collided = watcher.collided_count();
    if collided > 0 {
        eprintln!("{collided} dosya ad çakışması yüzünden atlandı");
    }
    Ok(match end {
        WatchEnd::Canceled => exit::CANCELED,
        WatchEnd::Finished if watcher.failed_count() > 0 || collided > 0 => exit::WATCH_FAILURES,
        WatchEnd::Finished => exit::IN_BAND,
    })
}

fn rejected(message: String) -> Shrunk {
    eprintln!("{message}");
    Shrunk {
        code: exit::USAGE,
        output: None,
        error: Some(message),
    }
}

fn shrink(request: &Request, folder: Option<&Path>, cancel: &Cancel) -> Result<Shrunk, String> {
    let started = Instant::now();
    let quiet = request.titles.json;
    let resolved = match profiles::resolve(request, settings_folder().as_deref()) {
        Ok(resolved) => resolved,
        Err(message) => return Ok(rejected(message)),
    };
    for note in &resolved.notes {
        eprintln!("{note}");
    }
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let input = absolute(&request.input).map_err(|e| e.to_string())?;
    let info =
        probe_media(&tools, &input, request.titles.scan, cancel).map_err(|e| e.to_string())?;
    if request.titles.scan {
        println!("{}", request.titles.inventory(&info).trim_end_matches('\n'));
        return Ok(Shrunk {
            code: exit::IN_BAND,
            output: None,
            error: None,
        });
    }
    let info = match request.titles.apply(info) {
        Ok(info) => info,
        Err(error) => {
            let message = vidshrink_cli::source_titles::title_message(error, request.titles.title);
            eprintln!("{message}");
            return Ok(Shrunk {
                code: exit::USAGE,
                output: None,
                error: Some(message),
            });
        }
    };
    let capabilities = Capabilities::load(&tools, cancel).map_err(|e| e.to_string())?;
    let mut options = request.plan_options_with(resolved.profile.as_ref());
    let external = &request.external;
    let (subtitles, mut copies) = match external.readable_subtitles(Path::new(&info.file_path)) {
        Ok(found) => found,
        Err(message) => return Ok(rejected(message)),
    };
    options.external_subtitles = subtitles;
    options.external_audio = match external.audio_file() {
        Ok(audio) => audio,
        Err(message) => return Ok(rejected(message)),
    };
    match external.burn_filters(&info, &mut options.filters) {
        Ok(copy) => copies.extend(copy),
        Err(message) => return Ok(rejected(message)),
    }
    for copy in &copies {
        eprintln!("{}", copy.note());
    }
    if external.scan {
        eprintln!("altyazı paketleri sayılıyor");
        let pick = find_foreign_audio(
            &info,
            options.preferred_language.as_deref().or(Some("tr")),
            &|args| run(&tools.ffprobe, args, None, cancel),
        )
        .map_err(|e| e.to_string())?;
        eprintln!("{}", external::scan_message(&pick));
        options.filters.burn_subtitle = pick
            .number
            .and_then(|n| i32::try_from(n).ok())
            .map(|n| n - 1);
    }
    let burns = options.filters.burn_subtitle.is_some() || options.filters.burn_file.is_some();
    if burns
        && filters::image_burn_stream(&info, &options.filters).is_none()
        && !capabilities.has_filter(filters::BURN_FILTER_NAME)
    {
        return Err("bu ffmpeg altyazı yakamıyor: subtitles süzgeci (libass) yok".into());
    }
    let problems = filters::validate(&info, &options.filters);
    if !problems.is_empty() {
        return Ok(rejected(format!(
            "süzgeç geçersiz: {}",
            problems.join("; ")
        )));
    }
    options.trim = match request.tuning.trim(&info) {
        Ok(trim) => trim,
        Err(message) => return Ok(rejected(message)),
    };
    if options.audio_denoise && !capabilities.has_filter("afftdn") {
        return Err("bu ffmpeg sesi temizleyemiyor: afftdn süzgeci yok".into());
    }
    let meter = Meter {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    if let Some(mode) = request.crop {
        let samples = meter.crop_samples(&info).map_err(|e| e.to_string())?;
        let decide = match mode {
            CropMode::Auto => crop::decide,
            CropMode::Conservative => crop::decide_conservative,
        };
        options.filters.crop = decide(&samples, info.width, info.height);
        let message = options.filters.crop.map_or_else(
            || "kırpılacak siyah kenar bulunamadı".to_owned(),
            |rect| format!("siyah kenar kırpılıyor: {rect}"),
        );
        if quiet {
            eprintln!("{message}");
        } else {
            println!("{message}");
        }
    }
    let mut scene_list = Vec::new();
    let (mut profile, scene_seconds) = if request.measure {
        eprintln!("sahneler taranıyor");
        let scenes = meter.scenes(&info).map_err(|e| e.to_string())?;
        let profile = meter
            .profile(&info, &options, scenes.as_deref(), |stage| {
                eprintln!(
                    "{}",
                    match stage {
                        MeasureStage::Probing => "zorluk ölçülüyor",
                        MeasureStage::Calibrating => "kalite ayarlanıyor",
                    }
                );
            })
            .map_err(|e| e.to_string())?;
        let seconds = scenes.as_deref().map(scene_seconds);
        scene_list = scenes.unwrap_or_default();
        (Some(profile), seconds)
    } else {
        (None, None)
    };
    let mut bound = None;
    if let Some(quality) = request.tuning.quality {
        let settled = match profile.clone() {
            Some(profile) => profile,
            None => {
                calculator::build(&info, &options, None, Some(&capabilities))
                    .map_err(|e| e.to_string())?
                    .profile
            }
        };
        let found = calculator::target_mb_for_quality(
            &info,
            &options,
            quality,
            Some(&settled),
            Some(&capabilities),
        )
        .map_err(|e| e.to_string())?;
        let rounded = yuvarla(found.target_mb, 1);
        options.target_mb = if rounded > 0.0 {
            rounded
        } else {
            found.target_mb
        };
        bound = Some((quality, found.bound));
        if !quiet && !request.plan_only {
            println!(
                "kalite {} istendi, hedef {} MB",
                bicim(quality, "0.#"),
                bicim(options.target_mb, "0.##")
            );
        }
        profile = Some(settled);
    }
    let decided = calculator::build(&info, &options, profile.as_ref(), Some(&capabilities))
        .map_err(|e| e.to_string())?;
    if let Some(rate) = options.audio_sample_rate
        && decided
            .plan
            .streams
            .as_ref()
            .is_some_and(|s| s.rejected_sample_rate().is_some())
    {
        return Ok(rejected(format!(
            "seçilen ses kodeği {rate} Hz örnekleme hızını yazamıyor"
        )));
    }
    let container = decided
        .plan
        .streams
        .as_ref()
        .map_or(OutputContainer::Mp4, |s| s.container);
    let output = output_path(request, &input, folder, container).map_err(|e| e.to_string())?;
    if same_file(&input, &output) {
        eprintln!("{SAME_OUTPUT}");
        return Ok(Shrunk {
            code: exit::USAGE,
            output: None,
            error: Some(SAME_OUTPUT.to_owned()),
        });
    }
    let pass = match decided.plan.mode {
        EncodeMode::TwoPass => Pass::Second(None),
        _ => Pass::Single,
    };
    let described = if quiet || request.plan_only {
        let arguments = arguments::build(
            &info,
            &decided.plan,
            &output.to_string_lossy(),
            pass,
            BuildContext {
                availability: Some(&capabilities),
                scene_seconds: scene_seconds.as_deref(),
                null_sink: NULL_SINK,
            },
        )
        .map_err(|e| e.to_string())?;
        let report = PlanReport {
            command: if request.plan_only { "plan" } else { "kucult" },
            info: &info,
            options: &options,
            decided: &decided,
            output: &output,
            measured: request.measure,
            quality: bound,
            command_line: &arguments::to_command_line(&arguments),
            arguments: &arguments,
        };
        if request.plan_only {
            if quiet {
                println!("{:#}", report.json());
            } else {
                print!("{}", report.text());
            }
            return Ok(Shrunk {
                code: exit::IN_BAND,
                output: None,
                error: None,
            });
        }
        Some(report.json())
    } else {
        None
    };
    if free_bytes(&output).is_ok_and(|free| !has_enough_space(free, options.target_mb)) {
        let needed = megabytes(required_bytes(options.target_mb));
        return Err(format!(
            "diskte en az {} MB boş yer gerekiyor",
            bicim(needed, "0")
        ));
    }
    let plan = decided.plan;
    if !quiet && plan.mode != EncodeMode::PassThrough {
        println!(
            "plan: {} {}x{} {} fps, {} kb/s",
            plan.codec,
            plan.width,
            plan.height,
            bicim(plan.fps, "0.###"),
            plan.video_bitrate_k
        );
    }
    let terminal = std::io::stderr().is_terminal() && !quiet;
    let mut report = |progress: &EncodeProgress| {
        if terminal {
            show(progress);
        }
    };
    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    let job = EncodeJob {
        scene_seconds: scene_seconds.as_deref(),
        info: &info,
        output: &output,
        target_mb: options.target_mb,
        fill_policy: options.fill_policy,
    };
    let outcome = runner.encode_with_options(
        &job,
        plan,
        Some(&mut report),
        None,
        RunOptions {
            log_folder: log_folder().as_deref(),
            ..RunOptions::default()
        },
    );
    if terminal {
        eprint!("\r\x1b[K");
    }
    let result = match outcome {
        Ok(delivery) => delivery.result,
        Err(EncodeError::Canceled) => return Err("iptal edildi".into()),
        Err(error) => return Err(error.to_string()),
    };
    let elapsed = started.elapsed();
    let score = if request.vmaf && result.success && result.output_path.is_file() {
        eprintln!("VMAF ölçülüyor");
        let measured = vmaf_window(&info, &options, &result.plan_used)
            .map_err(str::to_owned)
            .and_then(|window| {
                let scratch = std::env::temp_dir();
                let meter = quality::Meter {
                    tools: &tools,
                    scratch: &scratch,
                    cancel,
                    has_filter: &|name| capabilities.has_filter(name),
                };
                if !meter.is_available() {
                    return Err("bu ffmpeg'de libvmaf ya da zscale süzgeci yok".into());
                }
                meter
                    .measure(&input, &result.output_path, window, false, &scene_list)
                    .map_err(|e| e.to_string())
            });
        match measured {
            Ok(score) => {
                if let Some(message) = &score.message {
                    eprintln!("VMAF ölçülemedi: {message}");
                }
                Some(score)
            }
            Err(message) => {
                eprintln!("VMAF ölçülemedi: {message}");
                None
            }
        }
    } else {
        None
    };
    if let Some(described) = described {
        let report = with_result(described, &result, elapsed, score.as_ref());
        if request.json_line {
            println!("{report}");
        } else {
            println!("{report:#}");
        }
    }
    for attempt in result.trace.iter().filter(|_| !quiet) {
        println!(
            "deneme {}: {} MB hedeflendi, {} MB çıktı ({})",
            attempt.number,
            bicim(attempt.aim_mb, "0.##"),
            bicim(attempt.actual_mb, "0.##"),
            attempt.branch
        );
    }
    for option in &result.dropped_options {
        eprintln!("uyarı: {option}");
    }
    if let Some(error) = &result.error {
        eprintln!("hata: {error}");
    }
    if result.success && !quiet {
        println!(
            "{} ({} MB, hedef {} MB)",
            result.output_path.display(),
            bicim(result.output_mb, "0.##"),
            bicim(options.target_mb, "0.##")
        );
        if request.vmaf {
            println!("{}", vmaf_text(score.as_ref()));
        }
    }
    Ok(Shrunk {
        code: exit_code(&result),
        output: Some(result.output_path).filter(|p| p.is_file()),
        error: result.error,
    })
}
