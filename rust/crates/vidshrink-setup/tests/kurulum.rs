#![cfg(windows)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use vidshrink_core::setup::identity::{
    APP, FOLDER, LAUNCHER, ROOT_UNINSTALLER, SETUP, SHORTCUT, legacy,
};
use vidshrink_core::setup::pins::{LIBMPV, VULKAN, VULKAN_LICENSE};
use vidshrink_core::setup::{ClassesRoot, Pin, PinnedFile, Pins, Registry, Texts, Value};
use vidshrink_core::update::architecture::decide;
use vidshrink_setup::fetch::{agent, latest_tag, tag_of};
use vidshrink_setup::host::Shortcuts;
use vidshrink_setup::remote::RemoteFile;
use vidshrink_setup::shortcuts::ShellShortcuts;
use vidshrink_setup::{Holder, Host, Options, SetupError, UserRegistry, install, uninstall};
use vidshrink_update::hash_bytes;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const TAG: &str = "v9.8.7";

struct Scene {
    folder: PathBuf,
    key: String,
    log: Arc<Mutex<Vec<String>>>,
    delays: Rc<RefCell<Vec<u64>>>,
    broadcasts: Rc<Cell<u32>>,
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = UserRegistry.delete_tree(&self.key);
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut writer = ZipWriter::new(File::create(path).unwrap());
    for (name, bytes) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap();
}

fn text(value: &str) -> &'static str {
    Box::leak(value.to_owned().into_boxed_str())
}

fn pinned(files: &[(&str, &[u8])]) -> Pin {
    let files: Vec<PinnedFile> = files
        .iter()
        .map(|(name, bytes)| PinnedFile {
            entry: text(name),
            name: text(name),
            sha256: text(&hash_bytes(bytes)),
        })
        .collect();
    Pin {
        url: "https://127.0.0.1:1/yok.zip",
        archive_sha256: None,
        files: Box::leak(files.into_boxed_slice()),
    }
}

impl Scene {
    fn new(name: &str) -> Self {
        let id = format!("{name}-{}", std::process::id());
        let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
        let temp = temp.to_string_lossy().replace(r"\\?\", "");
        let folder = Path::new(&temp).join(format!("vidshrink-kurulum-{id}"));
        let scene = Self {
            key: format!(r"Software\VidShrink-Test\{id}"),
            folder,
            log: Arc::default(),
            delays: Rc::default(),
            broadcasts: Rc::default(),
        };
        for folder in ["yayin", "araclar/libmpv", "araclar/ffmpeg", "is", "Local"] {
            fs::create_dir_all(scene.folder.join(folder)).unwrap();
        }
        let tools = scene.folder.join("araclar");
        fs::write(tools.join("libmpv").join(LIBMPV), b"mpv").unwrap();
        fs::write(tools.join("libmpv").join(VULKAN), b"vulkan").unwrap();
        fs::write(tools.join("libmpv").join(VULKAN_LICENSE), b"lisans").unwrap();
        fs::write(tools.join("ffmpeg/ffmpeg.exe"), b"ffmpeg").unwrap();
        fs::write(tools.join("ffmpeg/ffprobe.exe"), b"ffprobe").unwrap();
        fs::write(scene.folder.join(SETUP), b"kurucu").unwrap();
        scene.release(b"uygulama-1");
        scene
    }

    fn release(&self, app: &[u8]) {
        self.publish(&[(APP, app), ("dil/tr.txt", b"tr")]);
    }

    fn publish(&self, app: &[(&str, &[u8])]) {
        let folder = self.folder.join("yayin");
        let app_name = vidshrink_core::update::names::app_archive("win-x64");
        let launcher_name = vidshrink_core::update::names::launcher_archive("win-x64");
        zip(&folder.join(&app_name), app);
        zip(&folder.join(&launcher_name), &[(LAUNCHER, b"baslatici")]);
        let mut sums = String::new();
        for name in [&app_name, &launcher_name] {
            let hash = hash_bytes(&fs::read(folder.join(name)).unwrap());
            sums += &format!("{hash}  {name}\n");
        }
        let checksums = vidshrink_core::update::names::checksums("win-x64");
        fs::write(folder.join(checksums), sums).unwrap();
    }

    fn root(&self) -> PathBuf {
        self.folder.join("Local").join("Programs").join(FOLDER)
    }

    fn options(&self) -> Options {
        Options {
            install_root: self.root().to_string_lossy().into_owned(),
            local_app_data: self.folder.join("Local").to_string_lossy().into_owned(),
            work_root: self.folder.join("is"),
            classes: ClassesRoot::parse(&format!(r"HKCU:\{}\Classes", self.key)).unwrap(),
            language: "tr".into(),
            skip_shortcuts: false,
            no_launch: true,
            shortcut_folder: Some(self.folder.join("kisayol")),
            asset_source: Some(self.folder.join("yayin")),
            tag: Some(TAG.into()),
            download_ffmpeg: true,
            offline_tools: Some(self.folder.join("araclar")),
            offline_rid: Some("win-x64".into()),
            pins: Some(Box::leak(Box::new(Pins {
                libmpv: pinned(&[(LIBMPV, b"mpv")]),
                vulkan: pinned(&[(VULKAN, b"vulkan")]),
                ffmpeg: pinned(&[("ffmpeg.exe", b"ffmpeg"), ("ffprobe.exe", b"ffprobe")]),
            }))),
            register_uninstall: true,
            add_to_path: true,
            remove_settings: false,
            settings_folder: Some(self.folder.join("ayar")),
        }
    }

    fn host(&self) -> Host {
        let log = Arc::clone(&self.log);
        let delays = Rc::clone(&self.delays);
        let broadcasts = Rc::clone(&self.broadcasts);
        Host {
            log: Box::new(move |line| log.lock().unwrap().push(line.to_owned())),
            step: Box::new(|_, _, _| {}),
            registry: Box::new(UserRegistry),
            holders: Box::new(|_| Vec::new()),
            delay: Box::new(move |delay| delays.borrow_mut().push(delay.as_millis() as u64)),
            find_tool: Box::new(|_| None),
            shortcuts: Some(Box::new(ShellShortcuts {
                texts: Texts::new("tr"),
            })),
            package: None,
            windows11: true,
            ui_language: "tr".into(),
            architecture: decide(&[Some("AMD64")], true),
            launch: Box::new(|_| panic!("başlatılmamalıydı")),
            association_changed: Box::new(|| {}),
            environment_changed: Box::new(move || broadcasts.set(broadcasts.get() + 1)),
            setup_executable: Some(self.folder.join(SETUP)),
            process: self.folder.join(SETUP).to_string_lossy().into_owned(),
            desktop: self.folder.join("masaustu"),
            programs: self.folder.join("programlar"),
            holder_wait: Duration::from_secs(1),
        }
    }

    fn dump(&self) -> BTreeMap<String, Value> {
        fn walk(key: &str, found: &mut BTreeMap<String, Value>) {
            for name in UserRegistry.names(key) {
                let value = UserRegistry.get(key, &name).unwrap();
                found.insert(format!("{key}|{name}"), value);
            }
            for child in UserRegistry.subkeys(key) {
                walk(&format!(r"{key}\{child}"), found);
            }
        }
        let mut found = BTreeMap::new();
        walk(&self.key, &mut found);
        found
    }

    fn siblings(&self) -> Vec<String> {
        fs::read_dir(self.root().parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    fn logged(&self, key: &str) -> bool {
        let sentence = Texts::new("tr").get(key);
        self.log.lock().unwrap().contains(&sentence)
    }
}

fn read(path: PathBuf) -> Vec<u8> {
    fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn kur_guncelle_kaldir() {
    let scene = Scene::new("tam");
    let (options, root) = (scene.options(), scene.root());
    let first = install(&options, &scene.host()).unwrap();
    assert_eq!(first.version, "9.8.7");
    assert!(!first.libmpv_reused);
    assert!(first.ffmpeg_downloaded);
    assert_eq!(read(root.join("app").join(APP)), b"uygulama-1");
    assert_eq!(read(root.join("app/dil/tr.txt")), b"tr");
    assert_eq!(read(root.join(LAUNCHER)), b"baslatici");
    assert_eq!(read(root.join(ROOT_UNINSTALLER)), b"kurucu");
    assert_eq!(read(root.join("tools/libmpv").join(LIBMPV)), b"mpv");
    assert_eq!(read(root.join("tools/libmpv").join(VULKAN)), b"vulkan");
    assert_eq!(
        read(root.join("tools/libmpv").join(VULKAN_LICENSE)),
        b"lisans"
    );
    assert_eq!(read(root.join("tools/ffmpeg/ffprobe.exe")), b"ffprobe");
    assert!(root.join("bin/vidshrink.cmd").is_file());
    assert_eq!(fs::read_dir(scene.folder.join("is")).unwrap().count(), 0);
    let shortcuts = ShellShortcuts {
        texts: Texts::new("tr"),
    };
    let menu = scene.folder.join("kisayol").join("Programs").join(FOLDER);
    let link = scene.folder.join("kisayol").join(SHORTCUT);
    let launcher = root.join(LAUNCHER).to_string_lossy().into_owned();
    assert_eq!(shortcuts.target(&link), Some(launcher.clone()));
    assert_eq!(shortcuts.target(&menu.join(SHORTCUT)), Some(launcher));
    assert_eq!(fs::read_dir(&menu).unwrap().count(), 2);
    let written = scene.dump();
    assert!(written.len() > 100, "{}", written.len());
    assert_eq!(scene.broadcasts.get(), 0);

    scene.release(b"uygulama-2");
    fs::remove_dir_all(scene.folder.join("araclar/libmpv")).unwrap();
    let second = install(&options, &scene.host()).unwrap();
    assert!(second.libmpv_reused);
    assert_eq!(read(root.join("app").join(APP)), b"uygulama-2");
    assert_eq!(read(root.join("tools/libmpv").join(LIBMPV)), b"mpv");
    assert_eq!(
        read(root.join("tools/libmpv").join(VULKAN_LICENSE)),
        b"lisans"
    );
    assert_eq!(scene.siblings(), [FOLDER]);
    assert_eq!(scene.dump(), written);

    let foreign = menu.join("baska.lnk");
    let outside = scene.folder.join(SETUP);
    shortcuts
        .write(&foreign, &outside, &scene.folder, &outside)
        .unwrap();
    fs::create_dir_all(scene.folder.join("ayar")).unwrap();
    uninstall(&options, &scene.host()).unwrap();
    assert!(!root.exists());
    assert!(!link.exists());
    assert!(foreign.exists());
    assert_eq!(fs::read_dir(&menu).unwrap().count(), 1);
    assert!(scene.folder.join("ayar").exists());
    let left = scene.dump();
    assert!(
        left.keys().all(|key| key.contains(r"\Environment|")),
        "{left:?}"
    );
    uninstall(&options, &scene.host()).unwrap();
}

#[test]
fn yarida_kalan_kurulum_eskisini_geri_getirir() {
    let scene = Scene::new("geri");
    let root = scene.root();
    install(&scene.options(), &scene.host()).unwrap();
    scene.publish(&[("bos.txt", b"")]);
    let error = install(&scene.options(), &scene.host()).unwrap_err();
    assert_eq!(error.to_string(), Texts::new("tr").get("setup.app.missing"));
    assert_eq!(read(root.join("app").join(APP)), b"uygulama-1");
    assert_eq!(read(root.join("tools/libmpv").join(LIBMPV)), b"mpv");
    assert_eq!(scene.siblings(), [FOLDER]);
    assert_eq!(fs::read_dir(scene.folder.join("is")).unwrap().count(), 0);
}

#[test]
fn bozuk_ozet_eski_kuruluma_dokunmaz() {
    let scene = Scene::new("ozet");
    install(&scene.options(), &scene.host()).unwrap();
    let archive = vidshrink_core::update::names::app_archive("win-x64");
    fs::write(scene.folder.join("yayin").join(archive), b"bozuk").unwrap();
    assert!(install(&scene.options(), &scene.host()).is_err());
    assert_eq!(read(scene.root().join("app").join(APP)), b"uygulama-1");
}

#[test]
fn programs_disina_kurulmaz() {
    let scene = Scene::new("disari");
    let mut options = scene.options();
    options.install_root = scene.folder.join("baska").to_string_lossy().into_owned();
    assert!(install(&options, &scene.host()).is_err());
    fs::create_dir_all(scene.folder.join("baska")).unwrap();
    uninstall(&options, &scene.host()).unwrap();
    assert!(scene.folder.join("baska").exists());
}

#[test]
fn baska_mimarinin_paketi_reddedilir() {
    let scene = Scene::new("mimari");
    let mut options = scene.options();
    options.offline_rid = Some("win-arm64".into());
    assert!(install(&options, &scene.host()).is_err());
    let mut host = scene.host();
    host.architecture = decide(&[Some("x86")], false);
    assert!(install(&scene.options(), &host).is_err());
}

#[test]
fn metin_olmayan_path_ezilmez() {
    let scene = Scene::new("path");
    let options = scene.options();
    let key = options.classes.environment_key();
    UserRegistry.set(&key, "Path", &Value::Number(7)).unwrap();
    install(&options, &scene.host()).unwrap();
    assert!(matches!(
        UserRegistry.get(&key, "Path"),
        Some(Value::Number(7))
    ));
}

struct Stuck {
    killed: Rc<Cell<bool>>,
    dies: bool,
}

impl Holder for Stuck {
    fn name(&self) -> &str {
        legacy::FOLDER
    }
    fn id(&self) -> u32 {
        42
    }
    fn kill(&self) -> io::Result<()> {
        self.killed.set(self.dies);
        Ok(())
    }
    fn wait(&self, _: Duration) -> bool {
        self.dies
    }
}

fn locked(scene: &Scene, dies: bool) -> (Result<(), SetupError>, u32) {
    let killed = Rc::new(Cell::new(false));
    let mut host = scene.host();
    let state = Rc::clone(&killed);
    host.holders = Box::new(move |_| {
        if state.get() {
            return Vec::new();
        }
        vec![Box::new(Stuck {
            killed: Rc::clone(&state),
            dies,
        })]
    });
    let tries = Cell::new(0);
    let result = vidshrink_setup::locked::run("X", &host, Texts::new("tr"), || {
        tries.set(tries.get() + 1);
        if killed.get() {
            return Ok(());
        }
        Err(io::ErrorKind::PermissionDenied.into())
    });
    (result, tries.get())
}

#[test]
fn kilitli_klasor_merdiveni() {
    let scene = Scene::new("kilit");
    let (result, tries) = locked(&scene, true);
    result.unwrap();
    assert_eq!((tries, scene.delays.take()), (3, vec![200]));
    let (result, tries) = locked(&scene, false);
    let message = result.unwrap_err().to_string();
    assert!(message.contains("(PID 42)"), "{message}");
    assert_eq!((tries, scene.delays.take()), (2, vec![200]));
    let mut count = 0;
    let result = vidshrink_setup::locked::run("X", &scene.host(), Texts::new("tr"), || {
        count += 1;
        Err(io::ErrorKind::PermissionDenied.into())
    });
    assert!(result.is_err());
    assert_eq!(count, 6);
    assert_eq!(scene.delays.take(), [200, 400, 800, 1600, 3200]);
}

#[test]
fn kayit_degerleri_gidip_gelir() {
    let scene = Scene::new("kayit");
    let long = "ş".repeat(5000);
    let values = [
        ("", Value::Text("varsayılan".into())),
        ("uzun", Value::Text(long)),
        ("ac", Value::Expand("%TEMP%\\a".into())),
        ("sayi", Value::Number(u32::MAX)),
        ("bos", Value::Empty),
    ];
    let key = format!(r"{}\alt\daha", scene.key);
    for (name, value) in &values {
        UserRegistry.set(&key, name, value).unwrap();
        assert_eq!(UserRegistry.get(&key, name).as_ref(), Some(value), "{name}");
    }
    assert_eq!(UserRegistry.names(&key).len(), values.len());
    assert_eq!(UserRegistry.subkeys(&scene.key), ["alt"]);
    UserRegistry.delete_value(&key, "uzun").unwrap();
    UserRegistry.delete_value(&key, "uzun").unwrap();
    assert_eq!(UserRegistry.get(&key, "uzun"), None);
    assert!(UserRegistry.delete_tree("").is_err());
    UserRegistry.delete_tree(&scene.key).unwrap();
    UserRegistry.delete_tree(&scene.key).unwrap();
    assert!(!UserRegistry.exists(&scene.key));
}

fn serve(body: Vec<u8>, requests: Arc<Mutex<Vec<String>>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let body = Arc::new(body);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let (body, requests) = (Arc::clone(&body), Arc::clone(&requests));
            thread::spawn(move || {
                let mut stream = stream.unwrap();
                let mut head = Vec::new();
                let mut byte = [0u8];
                while !head.ends_with(b"\r\n\r\n") {
                    if stream.read(&mut byte).unwrap_or(0) == 0 {
                        return;
                    }
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).to_lowercase();
                if head.starts_with("get /son ") {
                    let _ = stream.write_all(
                        b"HTTP/1.1 302 Found\r\nLocation: https://x/releases/tag/v1.2%2B3\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    return;
                }
                let range = head
                    .lines()
                    .find_map(|line| line.strip_prefix("range: bytes="))
                    .unwrap_or_default()
                    .to_owned();
                requests.lock().unwrap().push(range.clone());
                let (start, end) = range.split_once('-').unwrap();
                if start.is_empty() {
                    let _ = stream.write_all(
                        b"HTTP/1.1 501 Not Implemented\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    return;
                }
                let (start, end): (usize, usize) = (start.parse().unwrap(), end.parse().unwrap());
                let _ = write!(
                    stream,
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len(),
                    end - start + 1
                );
                let _ = stream.write_all(&body[start..=end]);
            });
        }
    });
    format!("http://{address}")
}

#[test]
fn uzak_arsivden_yalniz_istenen_dosya_okunur() {
    let mut noise = vec![0u8; 3 << 20];
    let mut state = 1u32;
    for byte in &mut noise {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *byte = (state >> 24) as u8;
    }
    let path = std::env::temp_dir().join(format!("vidshrink-uzak-{}.zip", std::process::id()));
    zip(
        &path,
        &[
            ("a/bir.bin", &noise),
            ("a/iki.exe", b"iki"),
            ("a/uc.bin", &noise),
        ],
    );
    let body = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let requests = Arc::default();
    let url = serve(body.clone(), Arc::clone(&requests));
    let failed = |status: u16| SetupError::Message(status.to_string());
    let remote = RemoteFile::open(&agent(false), &url, failed).unwrap();
    let mut archive = ZipArchive::new(remote).unwrap();
    let mut found = Vec::new();
    archive
        .by_name("a/iki.exe")
        .unwrap()
        .read_to_end(&mut found)
        .unwrap();
    assert_eq!(found, b"iki");
    let mut whole = Vec::new();
    archive
        .by_name("a/bir.bin")
        .unwrap()
        .read_to_end(&mut whole)
        .unwrap();
    assert!(whole == noise);
    assert!(requests.lock().unwrap().len() <= 5, "{requests:?}");

    let mut remote = RemoteFile::open(&agent(false), &url, failed).unwrap();
    for position in [5_000_000usize, 10, 2_000_000, body.len() - 5] {
        remote.seek(SeekFrom::Start(position as u64)).unwrap();
        let mut piece = Vec::new();
        remote.by_ref().take(4096).read_to_end(&mut piece).unwrap();
        let end = body.len().min(position + 4096);
        assert!(piece == body[position..end], "{position}");
    }
}

#[test]
fn son_surum_yonlendirmeden_okunur() {
    let url = serve(vec![0], Arc::default());
    let tag = latest_tag(&agent(false), &format!("{url}/son"), Texts::new("tr")).unwrap();
    assert_eq!(tag, "v1.2+3");
    assert_eq!(
        tag_of("https://x/releases/tag/v1?a=b").as_deref(),
        Some("v1")
    );
    assert_eq!(tag_of("https://x/releases"), None);
    assert_eq!(tag_of("https://x/releases/tag/"), None);
}

#[test]
fn modern_menu_paketi_yoksa_bildirilir() {
    let scene = Scene::new("modern");
    let installed = install(&scene.options(), &scene.host()).unwrap();
    assert!(!installed.modern_menu);
    assert!(scene.logged("setup.shell.no-package"));
}
