use serde_json::{Value, json};
use vidshrink_recorder::{app_audio, audio::AudioCaptureDevice, hotkeys, input, level};

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

fn close(actual: f64, expected: &Value) {
    assert!(
        (actual - number(expected)).abs() < 1e-12,
        "{actual} != {expected}"
    );
}

fn integer(v: &Value) -> i32 {
    v.as_i64().unwrap().try_into().unwrap()
}

#[test]
fn csharp_recorder_helpers() {
    let data = include_str!("veri/kaydedici-yardimcilari.jsonl");
    for (i, line) in data.lines().enumerate() {
        let v: Value = serde_json::from_str(line).unwrap();
        match v["kind"].as_str().unwrap() {
            "compose" => {
                let version = v["major"]
                    .as_u64()
                    .map(|major| (major as u32, integer(&v["build"]) as u32));
                let supported =
                    app_audio::supported_version(v["windows"].as_bool().unwrap(), version);
                assert_eq!(json!(supported), v["supported"], "row {}", i + 1);
                let devices: Vec<AudioCaptureDevice> =
                    serde_json::from_value(v["devices"].clone()).unwrap();
                let sessions = v["sessions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| app_audio::AppAudioSession {
                        process_id: integer(&s["processId"]),
                        process_name: s["processName"].as_str().unwrap().to_owned(),
                        active: s["active"].as_bool().unwrap(),
                    })
                    .collect::<Vec<_>>();
                let result = app_audio::compose(
                    &devices,
                    supported,
                    &sessions,
                    integer(&v["own"]),
                    v["remembered"].as_str(),
                );
                let output = result
                    .iter()
                    .map(|d| {
                        let mut serialized = serde_json::to_value(d).unwrap();
                        serialized["reference"] = json!(d.reference());
                        serialized
                    })
                    .collect::<Vec<_>>();
                assert_eq!(json!(output), v["expected"], "row {}", i + 1);
            }
            "defaults" => assert_eq!(json!(hotkeys::write(&hotkeys::defaults())), v["expected"]),
            "hotkey" => {
                let result = hotkeys::read(v["input"].as_str().unwrap())
                    .and_then(|bindings| hotkeys::write(&bindings));
                assert_eq!(
                    json!(result),
                    v["expected"],
                    "row {} input {}",
                    i + 1,
                    v["input"]
                );
            }
            "arguments" => {
                let input: Vec<String> = serde_json::from_value(v["input"].clone()).unwrap();
                assert_eq!(json!(level::arguments(&input)), v["expected"]);
            }
            "peak" => {
                let db = level::db(integer(&v["peak"]));
                if v["db"].is_null() {
                    assert_eq!(db, f64::NEG_INFINITY);
                } else {
                    close(db, &v["db"]);
                }
                close(level::fraction(db), &v["fraction"]);
            }
            "hold" => {
                let previous = &v["previous"];
                let hold = level::Hold {
                    db: number(&previous["db"]),
                    held_seconds: number(&previous["heldSeconds"]),
                };
                let hold =
                    hold.advance(v["db"].as_f64().unwrap_or(f64::NAN), number(&v["elapsed"]));
                close(hold.db, &v["expected"]["db"]);
                close(hold.held_seconds, &v["expected"]["heldSeconds"]);
            }
            "smooth" => close(
                level::smooth(
                    number(&v["shown"]),
                    number(&v["target"]),
                    number(&v["elapsed"]),
                ),
                &v["expected"],
            ),
            "pcm" => {
                let bytes: Vec<u8> = serde_json::from_value(v["input"].clone()).unwrap();
                let offsets: Vec<usize> = serde_json::from_value(v["offsets"].clone()).unwrap();
                let mut window = level::Window::default();
                let mut output = Vec::new();
                let mut start = 0;
                for end in offsets.into_iter().chain([bytes.len()]) {
                    window.add(&bytes[start..end], |db| output.push(db));
                    start = end;
                }
                let expected = v["expected"].as_array().unwrap();
                assert_eq!(output.len(), expected.len());
                for (actual, expected) in output.into_iter().zip(expected) {
                    close(actual, expected);
                }
            }
            "keys" => {
                let mode = if v["shortcutsOnly"].as_bool().unwrap() {
                    input::Keys::ShortcutsOnly
                } else {
                    input::Keys::All
                };
                let mut tracker = input::KeyTracker::new(mode);
                let result = v["input"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|item| {
                        tracker.feed(
                            integer(&item["key"]) as u32,
                            item["down"].as_bool().unwrap(),
                        )
                    })
                    .collect::<Vec<_>>();
                assert_eq!(json!(result), v["expected"]);
            }
            kind => panic!("unexpected oracle kind {kind}"),
        }
    }
    assert!(data.lines().count() > 400);
}

#[test]
fn windows_desktop_worker_lifetimes() {
    if !cfg!(windows) || std::env::var("VIDSHRINK_RECORDER_DESKTOP").as_deref() != Ok("1") {
        eprintln!("SKIPPED: set VIDSHRINK_RECORDER_DESKTOP=1 in an interactive Windows session");
        return;
    }

    let modifiers = hotkeys::ALT | hotkeys::CONTROL | hotkeys::SHIFT;
    let first = hotkeys::Binding::bind(hotkeys::Action::PushToTalk, 0x87, modifiers).unwrap();
    let second = hotkeys::Binding::bind(hotkeys::Action::Toggle, 0x87, modifiers).unwrap();
    let (worker, failed) = hotkeys::GlobalHotkeys::register(&[first, second]).unwrap();
    assert_eq!(failed, vec![second]);
    drop(worker);
    let (worker, failed) = hotkeys::GlobalHotkeys::register(&[first]).unwrap();
    assert!(failed.is_empty());
    drop(worker);

    let options = input::Options {
        clicks: true,
        moves: true,
        keys: input::Keys::ShortcutsOnly,
    };
    let hooks = input::InputHooks::start(options).unwrap();
    drop(hooks);
    drop(input::InputHooks::start(options).unwrap());

    let actual = app_audio::list();
    assert!(
        actual
            .iter()
            .all(|s| s.process_id > 0 && !s.process_name.is_empty())
    );
    if actual.is_empty() {
        eprintln!("SKIPPED: no non-system WASAPI sessions present");
    }
}
