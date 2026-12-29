use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf, absolute};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use vidshrink_core::engine::codec::HostPlatform;
use vidshrink_core::setup::identity::{
    APP, APP_FOLDER, COMMAND_SHIM, FOLDER, LAUNCHER, ROOT_UNINSTALLER, SETUP, SHORTCUT,
};
use vidshrink_core::setup::pins::{LIBMPV, VULKAN, VULKAN_LICENSE};
use vidshrink_core::setup::{
    Bundle, Texts, association, labels, lists, menu, paths, pins, uninstall as entry, user_path,
};
use vidshrink_core::update::architecture::ArchitectureDecision;
use vidshrink_core::update::names;
use vidshrink_update::files::{read_text, write_text};
use vidshrink_update::install::LAUNCHER_VERSION_MARKER;
use vidshrink_update::stage::parse_checksums;
use vidshrink_update::store::{APP_VERSION_MARKER, write_marker};

use crate::fetch::{Fetcher, agent, extract_all, join, latest_tag};
use crate::host::{Host, Shortcuts};
use crate::{Options, Result, SetupError, locked};

const ASIDE: &str = ".eski-";
const SHELL_FOLDER: &str = "shell";
const TEMPLATE: &str = "AppxManifest.template.xml";
const MANIFEST: &str = "AppxManifest.xml";
const EXTENSION: &str = "VidShrink.ShellExtension.dll";

#[derive(Debug)]
pub struct Installed {
    pub version: String,
    pub root: String,
    pub libmpv_reused: bool,
    pub ffmpeg_downloaded: bool,
    pub modern_menu: bool,
    pub steps: Vec<(&'static str, u128)>,
}

struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn unique() -> String {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    format!("{:016x}", hasher.finish())
}

fn full_root(options: &Options) -> Result<String> {
    let full = absolute(&options.install_root)?;
    Ok(paths::normalize(&full.to_string_lossy()))
}

fn runtime(decision: &ArchitectureDecision, host: &Host, texts: Texts) -> Result<String> {
    if !matches!(decision.architecture, "x64" | "arm64") {
        return Err(match decision.assumed_note {
            None => texts.with("setup.arch.unsupported", &[&decision.architecture]),
            Some(_) => texts.get("setup.arch.32bit"),
        }
        .into());
    }
    if let Some(note) = decision.assumed_note {
        (host.log)(&texts.get(note));
    }
    Ok(names::rid(HostPlatform::Windows, decision.architecture))
}

pub fn install(options: &Options, host: &Host) -> Result<Installed> {
    let clock = Instant::now();
    let mut steps = Vec::new();
    let mut mark = |name| steps.push((name, clock.elapsed().as_millis()));
    let texts = Texts::resolve(&options.language, &host.ui_language);
    let step = |from, to, key| (host.step)(from, to, &texts.get(key));
    let log = |key| (host.log)(&texts.get(key));

    step(4, 10, "setup.step.preparing");
    log("setup.preparing");
    let rid = runtime(&host.architecture, host, texts)?;
    if let Some(bundle) = &options.offline_rid
        && !paths::same_text(bundle, &rid)
    {
        let archive = Bundle::archive_name(&rid);
        return Err(texts
            .with("setup.offline.rid-mismatch", &[bundle, &rid, &archive])
            .into());
    }
    let pins = options
        .pins
        .unwrap_or_else(|| pins::pins(host.architecture.architecture));
    let root = full_root(options)?;
    if !paths::under_programs(&root, &options.local_app_data) {
        return Err(texts.with("setup.root.outside-programs", &[&root]).into());
    }
    let base = Path::new(&root);
    let find = |name| {
        (!options.download_ffmpeg)
            .then(|| (host.find_tool)(name))
            .flatten()
    };
    let installed_tools = find("ffmpeg").zip(find("ffprobe"));

    let work = Work(
        options
            .work_root
            .join(format!("vidshrink-setup-{}", unique())),
    );
    fs::create_dir_all(&work.0)?;
    let fetcher = Fetcher {
        agent: agent(true),
        texts,
        log: &*host.log,
        work: &work.0,
        offline: options.offline_tools.as_deref(),
        cancelled: AtomicBool::new(false),
    };
    let archive_name = names::app_archive(&rid);
    let launcher_name = names::launcher_archive(&rid);
    let checksums_name = names::checksums(&rid);
    let libraries = base.join("tools").join("libmpv");

    let (tag, assets, libmpv, vulkan, fetched) = thread::scope(|scope| {
        let libmpv = scope.spawn(|| fetcher.library(&pins.libmpv, &libraries));
        let vulkan = scope.spawn(|| fetcher.library(&pins.vulkan, &libraries));
        let ffmpeg = installed_tools
            .is_none()
            .then(|| scope.spawn(|| fetcher.ffmpeg(&pins.ffmpeg)));
        if let Some(tools) = &options.offline_tools {
            (host.log)(&texts.with("setup.offline.using", &[&tools.display()]));
        } else if ffmpeg.is_some() {
            log("setup.ffmpeg.downloading");
        }
        let finish = || {
            step(10, 18, "setup.step.release");
            log("setup.release.searching");
            let tag = match &options.tag {
                Some(tag) => tag.clone(),
                None => latest_tag(&fetcher.agent, names::RELEASES_PAGE_URL, texts)?,
            };
            let version = tag.trim_start_matches('v');
            (host.log)(&texts.with("setup.version.installing", &[&version]));
            mark("etiket");
            (host.step)(18, 48, &texts.with("setup.step.download", &[&version]));
            log("setup.package.downloading");
            let assets = [&checksums_name, &archive_name, &launcher_name].map(|asset| {
                let (fetcher, tag) = (&fetcher, tag.clone());
                scope.spawn(move || fetcher.asset(options.asset_source.as_deref(), &tag, asset))
            });
            let assets = assets.map(join).into_iter().collect::<Result<Vec<_>>>()?;
            mark("yayin-indirildi");
            step(48, 62, "setup.step.tools");
            let libmpv = join(libmpv)?;
            let state = texts.get(if libmpv.reused {
                "setup.libmpv.reused"
            } else {
                "setup.libmpv.downloaded"
            });
            (host.log)(&texts.with("setup.libmpv.ready", &[&state]));
            let vulkan = join(vulkan)?;
            let fetched = ffmpeg.map(join).transpose()?;
            mark("araclar-hazir");
            Ok::<_, SetupError>((tag, assets, libmpv, vulkan, fetched))
        };
        let result = finish();
        if result.is_err() {
            fetcher.cancelled.store(true, Ordering::Relaxed);
        }
        result
    })?;
    let version = tag.trim_start_matches('v').to_owned();

    step(62, 70, "setup.step.verify");
    let checksums = parse_checksums(&read_text(&assets[0].0)?);
    for (name, (_, actual)) in [&archive_name, &launcher_name]
        .into_iter()
        .zip(&assets[1..])
    {
        let expected = checksums
            .iter()
            .find_map(|(file, hash)| paths::same_text(file, name).then_some(hash))
            .ok_or_else(|| texts.with("setup.checksum.missing", &[name]))?;
        if !paths::same_text(expected, actual) {
            return Err(texts
                .with("setup.checksum.mismatch", &[name, expected, actual])
                .into());
        }
    }
    log("setup.downloads.verified");

    step(70, 86, "setup.step.place");
    locked::close_holders(&root, host);
    remove_package(options, host)?;
    let aside = if base.exists() {
        let target = format!("{root}{ASIDE}{}", &unique()[..8]);
        locked::run(&root, host, texts, || fs::rename(&root, &target))?;
        Some(PathBuf::from(target))
    } else {
        None
    };
    mark("eski-kenara");

    let place = || -> Result<()> {
        fs::create_dir_all(base)?;
        let app = base.join(APP_FOLDER);
        thread::scope(|scope| {
            let app = scope.spawn(|| extract_all(&assets[1].0, &app));
            let launcher = extract_all(&assets[2].0, base);
            join(app).and(launcher)
        })?;
        write_marker(&app.join(APP_VERSION_MARKER), &version)?;
        write_marker(&base.join(LAUNCHER_VERSION_MARKER), &version)?;

        let tools = base.join("tools").join("ffmpeg");
        fs::create_dir_all(&tools)?;
        if let Some((ffmpeg, ffprobe)) = &installed_tools {
            fs::copy(ffmpeg, tools.join("ffmpeg.exe"))?;
            fs::copy(ffprobe, tools.join("ffprobe.exe"))?;
        }
        for file in fetched.iter().flatten() {
            if let Some(name) = file.file_name() {
                transfer(file, &tools.join(name))?;
            }
        }
        fs::create_dir_all(&libraries)?;
        let old = aside.as_ref().map(|a| a.join("tools").join("libmpv"));
        let source = |tool: &crate::fetch::Tool, name: &str| match &old {
            Some(old) if tool.reused => old.join(name),
            _ => tool.path.with_file_name(name),
        };
        transfer(&source(&libmpv, LIBMPV), &libraries.join(LIBMPV))?;
        transfer(&source(&vulkan, VULKAN), &libraries.join(VULKAN))?;
        let license = source(&vulkan, VULKAN_LICENSE);
        if license.is_file() {
            transfer(&license, &libraries.join(VULKAN_LICENSE))?;
        }
        place_uninstaller(base, host.setup_executable.as_deref());
        if !base.join(LAUNCHER).is_file() {
            return Err(texts.get("setup.launcher.missing").into());
        }
        if !app.join(APP).is_file() {
            return Err(texts.get("setup.app.missing").into());
        }
        Ok(())
    };
    if let Err(e) = place() {
        restore(&root, aside.as_deref(), host, texts);
        return Err(e);
    }
    mark("dosyalar-yerinde");

    let launcher = base.join(LAUNCHER);
    let mut modern = false;
    if !options.skip_shortcuts {
        step(86, 93, "setup.step.shell");
        modern = register_modern(options, host, base, texts)?;
        options.classes.require_write(&host.process, texts)?;
        let executable = launcher.to_string_lossy();
        let labels = labels::labels(labels::resolve(&options.language, &host.ui_language));
        let registry = &*host.registry;
        let shrink = menu::write(registry, &options.classes, &executable, labels)?;
        let associated = association::write(registry, &options.classes, &executable, &|path| {
            Path::new(path).is_file()
        })?;
        let kind = texts.get(if modern {
            "setup.menu.modern-and-classic"
        } else {
            "setup.menu.classic"
        });
        (host.log)(&texts.with("setup.menu.written", &[&lists::MEDIA.len(), &shrink, &kind]));
        (host.log)(&texts.with("setup.association.written", &[&associated]));
        step(93, 99, "setup.step.shortcut");
        write_shortcuts(options, host, base, texts)?;
        if options.classes.is_default() || host.shortcuts.is_some() {
            (host.association_changed)();
        }
    }
    mark("kabuk");
    register_app(options, host, &root, &version, texts)?;
    mark("uygulama-kaydi");
    if let Some(aside) = &aside {
        let _ = fs::remove_dir_all(aside);
    }
    sweep(base);
    (host.log)(&texts.with("setup.installed", &[&version, &root]));
    if !options.no_launch {
        (host.launch)(&launcher);
    }
    (host.step)(100, 100, &texts.with("setup.step.done", &[&version]));
    mark("bitti");
    Ok(Installed {
        version,
        root,
        libmpv_reused: libmpv.reused,
        ffmpeg_downloaded: fetched.is_some(),
        modern_menu: modern,
        steps,
    })
}

pub fn uninstall(options: &Options, host: &Host) -> Result<()> {
    let texts = Texts::resolve(&options.language, &host.ui_language);
    let root = full_root(options)?;
    let base = Path::new(&root);
    let registry = &*host.registry;
    options.classes.require_write(&host.process, texts)?;
    locked::close_holders(&root, host);
    let cleared = menu::remove(registry, &options.classes)?;
    let packages = u32::from(remove_package(options, host)?);
    let unlinked = association::remove(registry, &options.classes)?;
    if options.classes.is_default() {
        (host.association_changed)();
    }
    (host.log)(&texts.with(
        "setup.uninstall.menus-removed",
        &[&cleared, &packages, &unlinked],
    ));
    if !options.skip_shortcuts
        && let Some(shortcuts) = &host.shortcuts
    {
        remove_shortcuts(options, host, &**shortcuts, &root)?;
    }
    unregister_app(options, host, &root, texts)?;
    if paths::under_programs(&root, &options.local_app_data) {
        if base.exists() {
            locked::run(&root, host, texts, || fs::remove_dir_all(base))?;
        }
        sweep(base);
        (host.log)(&texts.with("setup.uninstalled", &[&root]));
    } else {
        (host.log)(&texts.with("setup.uninstall.outside-programs", &[&root]));
    }
    if options.remove_settings
        && let Some(settings) = options.settings_folder.as_deref()
        && settings.is_dir()
    {
        fs::remove_dir_all(settings)?;
        (host.log)(&texts.with("setup.settings.removed", &[&settings.display()]));
    }
    let copy = entry::setup_copy(&options.local_app_data);
    let running = host
        .setup_executable
        .as_deref()
        .is_some_and(|exe| paths::same(&exe.to_string_lossy(), &copy));
    if !running {
        let _ = fs::remove_file(copy);
    }
    Ok(())
}

fn transfer(source: &Path, target: &Path) -> io::Result<()> {
    fs::copy(source, target).map(|_| ())
}

fn remove_package(options: &Options, host: &Host) -> Result<bool> {
    match &host.package {
        Some(package) if options.classes.is_default() && package.registered() => {
            package.remove()?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn place_uninstaller(base: &Path, setup: Option<&Path>) {
    let target = base.join(ROOT_UNINSTALLER);
    if let Some(setup) = setup
        && setup.is_file()
        && !target.exists()
    {
        let _ = fs::copy(setup, target);
    }
}

fn restore(root: &str, aside: Option<&Path>, host: &Host, texts: Texts) {
    let base = Path::new(root);
    let _ = locked::run(root, host, texts, || match fs::remove_dir_all(base) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    });
    let Some(aside) = aside.filter(|aside| aside.exists()) else {
        return;
    };
    if !base.exists() {
        let _ = fs::rename(aside, base);
    }
    if aside.exists() {
        (host.log)(&texts.with("setup.restore.aside-left", &[&aside.display(), &root]));
    }
}

fn sweep(base: &Path) {
    let (Some(parent), Some(name)) = (base.parent(), base.file_name()) else {
        return;
    };
    let prefix = format!("{}{ASIDE}", name.to_string_lossy());
    for entry in fs::read_dir(parent).into_iter().flatten().flatten() {
        if paths::starts_with(&entry.file_name().to_string_lossy(), &prefix) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn register_modern(options: &Options, host: &Host, base: &Path, texts: Texts) -> Result<bool> {
    if !host.windows11 {
        return Ok(false);
    }
    let shell = base.join(SHELL_FOLDER);
    let template = shell.join(TEMPLATE);
    if !template.is_file() || !shell.join(EXTENSION).is_file() {
        (host.log)(&texts.get("setup.shell.no-package"));
        return Ok(false);
    }
    let Some(package) = host
        .package
        .as_ref()
        .filter(|_| options.classes.is_default())
    else {
        return Ok(false);
    };
    let manifest = shell.join(MANIFEST);
    write_text(&manifest, &menu::package_manifest(&read_text(&template)?))?;
    if package.registered() {
        package.remove()?;
    }
    if package.register(&manifest, base) {
        return Ok(true);
    }
    (host.log)(&texts.get("setup.shell.package-failed"));
    Ok(false)
}

fn shortcut_folders(options: &Options, host: &Host) -> (PathBuf, PathBuf) {
    match &options.shortcut_folder {
        Some(folder) => (folder.clone(), folder.join("Programs").join(FOLDER)),
        None => (host.desktop.clone(), host.programs.join(FOLDER)),
    }
}

fn write_shortcuts(options: &Options, host: &Host, base: &Path, texts: Texts) -> Result<()> {
    let Some(shortcuts) = &host.shortcuts else {
        return Ok(());
    };
    let (desktop, menu) = shortcut_folders(options, host);
    fs::create_dir_all(&desktop)?;
    fs::create_dir_all(&menu)?;
    let launcher = base.join(LAUNCHER);
    for folder in [&desktop, &menu] {
        shortcuts.write(&folder.join(SHORTCUT), &launcher, base, &launcher)?;
    }
    let uninstaller = base.join(ROOT_UNINSTALLER);
    if uninstaller.is_file() {
        let link = format!("{}.lnk", texts.get("setup.uninstaller.shortcut"));
        shortcuts.write(&menu.join(link), &uninstaller, base, &uninstaller)?;
    }
    Ok(())
}

fn remove_shortcuts(
    options: &Options,
    host: &Host,
    shortcuts: &dyn Shortcuts,
    root: &str,
) -> Result<()> {
    let inside = format!("{root}\\");
    let remove = |link: &Path| -> io::Result<bool> {
        let ours = link.is_file()
            && shortcuts
                .target(link)
                .is_some_and(|target| paths::starts_with(&target, &inside));
        if ours {
            fs::remove_file(link)?;
        }
        Ok(ours)
    };
    let (desktop, menu) = shortcut_folders(options, host);
    remove(&desktop.join(SHORTCUT))?;
    if !menu.is_dir() {
        return Ok(());
    }
    let mut removed = false;
    for entry in fs::read_dir(&menu)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            removed |= remove(&path)?;
        }
    }
    if removed && fs::read_dir(&menu)?.next().is_none() {
        fs::remove_dir(&menu)?;
    }
    Ok(())
}

fn command_folder(root: &str) -> String {
    paths::join(root, "bin")
}

fn register_app(
    options: &Options,
    host: &Host,
    root: &str,
    version: &str,
    texts: Texts,
) -> Result<()> {
    if !options.register_uninstall && !options.add_to_path {
        return Ok(());
    }
    if !options.classes.write_allowed(&host.process) {
        (host.log)(&texts.with(
            "setup.uninstall-entry.skipped",
            &[&SETUP, &options.classes.path()],
        ));
        return Ok(());
    }
    let registry = &*host.registry;
    if options.register_uninstall {
        write_entry(options, host, root, version, texts)?;
    }
    let bin = command_folder(root);
    let key = options.classes.environment_key();
    let listed = user_path::read(registry, &key).is_some_and(|v| user_path::contains(&v, &bin));
    if options.add_to_path || listed {
        fs::create_dir_all(&bin)?;
        write_text(
            &Path::new(&bin).join("vidshrink.cmd"),
            &format!("{COMMAND_SHIM}\r\n"),
        )?;
    }
    if options.add_to_path && path_is_text(host, &key) && user_path::register(registry, &key, &bin)?
    {
        (host.log)(&texts.with("setup.path.added", &[&bin]));
        if options.classes.is_default() {
            (host.environment_changed)();
        }
    }
    Ok(())
}

fn path_is_text(host: &Host, key: &str) -> bool {
    user_path::read(&*host.registry, key).is_some()
        || !host
            .registry
            .names(key)
            .iter()
            .any(|name| paths::same_text(name, "Path"))
}

fn write_entry(
    options: &Options,
    host: &Host,
    root: &str,
    version: &str,
    texts: Texts,
) -> Result<()> {
    let Some(source) = host.setup_executable.as_deref().filter(|p| p.is_file()) else {
        (host.log)(&texts.get("setup.uninstall-entry.no-setup"));
        return Ok(());
    };
    let copy = entry::setup_copy(&options.local_app_data);
    let target = Path::new(&copy);
    if !paths::same(&source.to_string_lossy(), &copy) {
        let copied = target
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::copy(source, target));
        if let Err(e) = copied
            && !target.is_file()
        {
            return Err(e.into());
        }
    }
    let key = options.classes.uninstall_key();
    let launcher = paths::join(root, LAUNCHER);
    entry::write(&*host.registry, &key, &copy, root, &launcher, version)?;
    (host.log)(&texts.with("setup.uninstall-entry.written", &[&key]));
    Ok(())
}

fn unregister_app(options: &Options, host: &Host, root: &str, texts: Texts) -> Result<()> {
    let registry = &*host.registry;
    let key = options.classes.uninstall_key();
    if entry::remove(registry, &key)? {
        (host.log)(&texts.with("setup.uninstall-entry.removed", &[&key]));
    }
    let bin = command_folder(root);
    if user_path::unregister(registry, &options.classes.environment_key(), &bin)? {
        (host.log)(&texts.with("setup.path.removed", &[&bin]));
        if options.classes.is_default() {
            (host.environment_changed)();
        }
    }
    Ok(())
}
