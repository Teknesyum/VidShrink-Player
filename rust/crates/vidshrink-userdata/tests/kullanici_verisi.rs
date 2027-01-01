use std::fs::{self, File, FileTimes};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use vidshrink_share::ShareLink;
use vidshrink_userdata::{
    Error,
    archive::{DataFolder, SettingsRecovery},
    history,
    keymap::{self, Binding, Input, Keymap, Map},
    ledger::{self, Ledger},
    naming,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn rows(kind: &str) -> impl Iterator<Item = Value> + '_ {
    include_str!("veri/kullanici-verisi.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(move |row| row["tur"] == kind)
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn share_path(path: &Path) -> std::path::PathBuf {
    path.join(ledger::FILE_NAME)
}

fn links(value: &Value) -> Vec<ShareLink> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let get = |name: &str| row[name].as_str().unwrap().to_owned();
            ShareLink {
                target_id: get("TargetId"),
                file_id: get("FileId"),
                url: get("Url"),
                file_name: get("FileName"),
                shared_at: get("SharedAt").parse().unwrap(),
                expires_at: row["ExpiresAt"].as_str().map(|s| s.parse().unwrap()),
                owner_token: row["OwnerToken"].as_str().map(str::to_owned),
            }
        })
        .collect()
}

fn assert_links(actual: &[ShareLink], expected: &[ShareLink]) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        assert_eq!(a.target_id, b.target_id);
        assert_eq!(a.file_id, b.file_id);
        assert_eq!(a.url, b.url);
        assert_eq!(a.file_name, b.file_name);
        assert_eq!(a.shared_at, b.shared_at);
        assert_eq!(a.expires_at, b.expires_at);
        assert!(a.owner_token == b.owner_token);
    }
}

#[test]
fn csharp_ledger_read_write_and_remove() {
    let temp = tempfile::tempdir().unwrap();
    let rust = temp.path().join("rust");
    let csharp = temp.path().join("csharp");
    fs::create_dir(&csharp).unwrap();
    let ledger = Ledger::new(&rust);
    assert!(ledger.list().unwrap().is_empty());
    for row in rows("ledger") {
        let expected = links(&row["json"]);
        fs::write(
            share_path(&csharp),
            serde_json::to_vec(&row["json"]).unwrap(),
        )
        .unwrap();
        assert_links(&Ledger::new(&csharp).list().unwrap(), &expected);
        match row["step"].as_str().unwrap() {
            "add" | "second" | "replace" => ledger.add(expected.last().unwrap()).unwrap(),
            "remove" => assert_eq!(ledger.remove("b").unwrap(), 1),
            step => panic!("{step}"),
        }
        assert_links(&ledger.list().unwrap(), &expected);
        let mut expected_json = row["json"].clone();
        for record in expected_json.as_array_mut().unwrap() {
            for name in ["SharedAt", "ExpiresAt"] {
                if let Some(value) = record.get_mut(name) {
                    *value = json!(
                        value
                            .as_str()
                            .unwrap()
                            .parse::<jiff::Timestamp>()
                            .unwrap()
                            .to_string()
                    );
                }
            }
        }
        assert_eq!(read_json(&share_path(&rust)), expected_json);
    }
}

#[test]
fn ledger_expiry_boundary_and_corrupt_bytes_are_preserved() {
    let temp = tempfile::tempdir().unwrap();
    let ledger = Ledger::new(temp.path());
    let row = rows("ledger").nth(1).unwrap();
    let entries = links(&row["json"]);
    let token = entries[0].owner_token.as_ref().unwrap();
    assert!(!format!("{:?}", entries[0]).contains(token));
    for entry in &entries {
        ledger.add(entry).unwrap();
    }
    let expiry = entries[0].expires_at.unwrap();
    assert_eq!(
        ledger
            .prune_expired(
                expiry
                    .checked_sub(jiff::SignedDuration::from_secs(1))
                    .unwrap()
            )
            .unwrap(),
        0
    );
    assert_eq!(ledger.prune_expired(expiry).unwrap(), 1);
    assert_links(&ledger.list().unwrap(), &entries[1..]);
    let corrupt = format!(r#"{{"OwnerToken":"{token}""#);
    let path = share_path(temp.path());
    fs::write(&path, &corrupt).unwrap();
    let error = ledger.add(&entries[0]).unwrap_err();
    assert!(matches!(error, Error::InvalidData));
    assert!(!format!("{error:?} {error}").contains(token));
    let backup = ledger.quarantine().unwrap().unwrap();
    assert_eq!(fs::read_to_string(backup).unwrap(), corrupt);
    assert!(!path.exists());
    ledger.add(&entries[0]).unwrap();
    assert_links(&ledger.list().unwrap(), &entries[..1]);
}

#[test]
fn baglantili_ust_klasor_kabul_edilir() {
    let temp = tempfile::tempdir().unwrap();
    let real = temp.path().join("gercek");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("kayit_1.mp4"), b"x").unwrap();
    fs::write(real.join("settings.json"), b"{}").unwrap();
    let link = temp.path().join("bag");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real, &link).unwrap();
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &real])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(history::list(&link, history::LIMIT).len(), 1);
    let names = DataFolder::new(&link).export(&link.join("yedek.zip"));
    assert_eq!(names.unwrap(), ["settings.json"]);
}

#[test]
fn csharp_output_name_settings_and_rendering() {
    let info = naming::NameInfo {
        stem: "örnek",
        target_mb: Some(12.5),
        height: Some(1080),
        codec: Some("libx265"),
        date: naming::NameDate {
            year: 2026,
            month: 12,
            day: 31,
            hour: 9,
            minute: 8,
            second: 7,
        },
        fps: Some(23.976),
        source_folder: Some("ham"),
        counter: Some(2),
        video_bitrate_k: Some(1400),
        ..Default::default()
    };
    for row in rows("name") {
        let mut data = json!({"preserve": true});
        if let Some(pattern) = row["pattern"].as_str() {
            let original = data.clone();
            let result = naming::write(data.as_object_mut().unwrap(), pattern);
            assert_eq!(result.is_ok(), row["valid"].as_bool().unwrap(), "{pattern}");
            if result.is_err() {
                assert_eq!(data, original);
                data[naming::KEY] = json!(pattern);
            }
        }
        let parsed = naming::parse(&data.to_string()).unwrap();
        assert_eq!(
            naming::stem(&parsed, &info),
            row["stem"].as_str().unwrap(),
            "{row}"
        );
        assert_eq!(parsed["preserve"], true);
    }
}

#[test]
fn csharp_default_shortcuts_and_input_parser() {
    for map in [Map::Player, Map::Editor, Map::Shell] {
        let expected: Vec<Binding> = rows("binding")
            .map(|row| serde_json::from_value::<Binding>(row).unwrap())
            .filter(|row| row.map == map)
            .collect();
        let actual: Vec<_> = keymap::defaults(map).cloned().collect();
        assert!(!expected.is_empty());
        assert_eq!(actual, expected);
        for (binding, input) in Keymap::default().slots(map) {
            assert_eq!(input.unwrap().canonical(), binding.id);
        }
    }
    for row in rows("parse") {
        let input = row["input"].as_str().unwrap();
        assert_eq!(
            Input::parse(input)
                .map(|parsed| parsed.canonical())
                .as_deref(),
            row["canon"].as_str(),
            "{input}"
        );
    }
}

#[test]
fn csharp_shortcut_conflicts_rebind_reset_and_reload() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path();
    let mut keys = Keymap::load(folder).unwrap();
    for row in rows("assign").chain(rows("reset")) {
        let map: Map = serde_json::from_value(row["map"].clone()).unwrap();
        if row["tur"] == "assign" {
            let id = row["id"].as_str().unwrap();
            let input = Input::parse(row["input"].as_str().unwrap()).unwrap();
            let preview = keys.conflicts(map, id, &input);
            let stolen = keys.assign(map, id, input).unwrap();
            assert_eq!(preview, stolen);
            let ids: Vec<_> = stolen.iter().map(|binding| &binding.id).collect();
            assert_eq!(json!(ids), row["stolen"]);
        } else {
            keys.reset(map);
        }
        keys.save(folder).unwrap();
        assert_eq!(read_json(&folder.join(keymap::FILE_NAME)), row["json"]);
        assert_eq!(Keymap::load(folder).unwrap(), keys);
    }
}

#[test]
fn keymap_invalid_overrides_are_ignored_and_empty_means_unassigned() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(keymap::FILE_NAME);
    fs::write(&path, br#"{"player":{"Key/Space/0":"nonsense","Key/F/0":"","future":"Press/Forward","typed":12},"editor":0}"#).unwrap();
    let mut keys = Keymap::load(temp.path()).unwrap();
    let current = |keys: &Keymap, id: &str| {
        keys.slots(Map::Player)
            .find(|(binding, _)| binding.id == id)
            .unwrap()
            .1
            .map(|input| input.canonical())
    };
    assert_eq!(
        current(&keys, "Key/Space/0").as_deref(),
        Some("Key/Space/0")
    );
    assert_eq!(current(&keys, "Key/F/0"), None);
    keys.unbind(Map::Player, "Key/Space/0").unwrap();
    keys.save(temp.path()).unwrap();
    assert_eq!(
        read_json(&path)["player"],
        json!({"Key/F/0":"","Key/Space/0":"","future":"Press/Forward"})
    );
}

fn zip_files(path: &Path, files: &[(&str, &[u8])]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, data) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn settings_archive_roundtrip_keeps_local_secrets_and_excludes_machine_data() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    let target = temp.path().join("target");
    for path in [&source, &target] {
        fs::create_dir(path).unwrap();
    }
    let settings = DataFolder::new(&source)
        .with_settings_name("alternate.json")
        .unwrap();
    fs::write(
        source.join("alternate.json"),
        br#"{"OPENSUBTITLESAPIKEY":"synthetic-source","volume":15}"#,
    )
    .unwrap();
    fs::write(source.join("player-recent.json"), b"[]").unwrap();
    for name in [
        "paylasimlar.json",
        "opensubtitles-session.dat",
        "masaustu-simgeleri.gizlendi",
    ] {
        fs::write(source.join(name), b"synthetic").unwrap();
    }
    let bundle = temp.path().join("settings.zip");
    assert_eq!(
        settings.export(&bundle).unwrap(),
        ["settings.json", "player-recent.json"]
    );
    let mut zip = ZipArchive::new(File::open(&bundle).unwrap()).unwrap();
    assert_eq!(zip.len(), 2);
    let mut text = String::new();
    zip.by_name("settings.json")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap(),
        json!({"volume":15})
    );
    drop(zip);
    fs::write(
        target.join("settings.json"),
        br#"{"openSubtitlesApiKey":"synthetic-local","volume":2}"#,
    )
    .unwrap();
    fs::write(target.join("paylasimlar.json"), b"unchanged").unwrap();
    assert_eq!(
        DataFolder::new(&target).import(&bundle).unwrap(),
        ["settings.json", "player-recent.json"]
    );
    assert_eq!(
        read_json(&target.join("settings.json")),
        json!({"volume":15,"openSubtitlesApiKey":"synthetic-local"})
    );
    assert_eq!(
        fs::read(target.join("paylasimlar.json")).unwrap(),
        b"unchanged"
    );
    assert!(!target.join(".userdata-restore").exists());
}

#[test]
fn archive_rejects_path_traversal_links_corruption_duplicates_and_oversize() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("data");
    fs::create_dir(&root).unwrap();
    let settings = root.join("settings.json");
    let zip_path = temp.path().join("bad.zip");
    fs::write(&settings, b"{}").unwrap();
    let data = DataFolder::new(&root);
    for name in [
        "../escaped.json",
        "/escaped.json",
        "C:/escaped.json",
        r"a\..\escaped.json",
    ] {
        zip_files(
            &zip_path,
            &[("settings.json", b"{\"new\":1}"), (name, b"{}")],
        );
        assert!(
            matches!(data.import(&zip_path), Err(Error::UnsafePath)),
            "{name}"
        );
        assert_eq!(fs::read(&settings).unwrap(), b"{}");
    }
    let mut zip = ZipWriter::new(File::create(&zip_path).unwrap());
    zip.add_symlink("settings.json", "../escape", SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    assert!(matches!(data.import(&zip_path), Err(Error::UnsafePath)));
    zip_files(&zip_path, &[("settings.json", b"[]")]);
    assert!(matches!(data.import(&zip_path), Err(Error::InvalidData)));
    zip_files(
        &zip_path,
        &[("SETTINGS.JSON", b"{}"), ("settings.json", b"{}")],
    );
    assert!(matches!(data.import(&zip_path), Err(Error::InvalidData)));
    let oversized = vec![0; 16 * 1024 * 1024 + 1];
    zip_files(&zip_path, &[("layout.json", &oversized)]);
    assert!(matches!(data.import(&zip_path), Err(Error::Limit)));
    assert_eq!(fs::read(&settings).unwrap(), b"{}");
    assert!(!root.join("layout.json").exists());
    assert!(!root.join(".userdata-restore").exists());
}

#[test]
fn settings_recovery_and_reset_have_bounded_scope() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = root.join("settings.json");
    let data = DataFolder::new(root);
    fs::write(&path, b"{\"valid\":true}").unwrap();
    assert_eq!(data.recover_settings().unwrap(), SettingsRecovery::None);
    fs::write(&path, b"broken").unwrap();
    assert_eq!(data.recover_settings().unwrap(), SettingsRecovery::Restored);
    assert_eq!(fs::read(&path).unwrap(), b"{\"valid\":true}");
    fs::remove_file(root.join("settings.json.yedek")).unwrap();
    fs::write(&path, b"broken again").unwrap();
    assert_eq!(
        data.recover_settings().unwrap(),
        SettingsRecovery::Defaulted
    );
    assert!(!path.exists());
    let projects = root.join("duzenleyici-projeleri");
    fs::create_dir(&projects).unwrap();
    fs::write(projects.join("old.vsproj.json"), b"previous").unwrap();
    fs::write(projects.join("readme.txt"), b"keep").unwrap();
    fs::write(root.join("paylasimlar.json.bozuk-1"), b"synthetic").unwrap();
    fs::write(root.join("update-health.json"), b"keep").unwrap();
    let removed = data.reset().unwrap();
    assert_eq!(removed.len(), 4);
    assert!(projects.join("readme.txt").exists());
    assert!(root.join("update-health.json").exists());
    assert!(data.reset().unwrap().is_empty());
}

#[test]
fn recent_recordings_filter_sort_and_limit_by_filesystem_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_750_000_000);
    for (name, later) in [
        ("kayit_B.MOV", 1),
        ("kayit_A.mp4", 1),
        ("kayit_C.gif", 0),
        ("kayit_D.mkv", 0),
        ("kayit_thumb.png", 2),
        ("imported.mp4", 2),
    ] {
        let mut file = File::create(temp.path().join(name)).unwrap();
        file.write_all(b"sample").unwrap();
        file.set_times(FileTimes::new().set_modified(time + Duration::from_secs(later)))
            .unwrap();
    }
    fs::create_dir(temp.path().join("kayit_folder.mp4")).unwrap();
    let recordings = history::list(temp.path(), 3);
    let names: Vec<_> = recordings
        .iter()
        .map(|row| row.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(names, ["kayit_A.mp4", "kayit_B.MOV", "kayit_C.gif"]);
    assert_eq!(recordings[0].written_at, time + Duration::from_secs(1));
    assert_eq!(recordings[0].bytes, 6);
    assert!(history::list(temp.path(), 0).is_empty());
    assert!(history::list(&temp.path().join("missing"), 20).is_empty());
}

#[cfg(unix)]
#[test]
fn archive_refuses_existing_symlink_targets() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("data");
    fs::create_dir(&root).unwrap();
    let escaped = temp.path().join("outside.json");
    fs::write(&escaped, b"original").unwrap();
    std::os::unix::fs::symlink(&escaped, root.join("settings.json")).unwrap();
    let bundle = temp.path().join("settings.zip");
    zip_files(&bundle, &[("settings.json", b"{}")]);
    assert!(matches!(
        DataFolder::new(&root).import(&bundle),
        Err(Error::UnsafePath)
    ));
    assert_eq!(fs::read(&escaped).unwrap(), b"original");
}
