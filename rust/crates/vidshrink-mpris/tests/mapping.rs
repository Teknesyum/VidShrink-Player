use std::path::Path;

use serde_json::{Value, json};
use vidshrink_mpris as mpris;
use vidshrink_mpris::{Command, Status};

fn status(row: &Value) -> Option<Status> {
    if row.is_null() {
        return None;
    }
    Some(Status {
        player_path: row["playerPath"].as_str().map(str::to_owned),
        playing: row["playing"].as_bool().unwrap(),
        position_seconds: row["positionSeconds"].as_f64().unwrap(),
        duration_seconds: row["durationSeconds"].as_f64(),
        title: row["title"].as_str().map(str::to_owned),
        ..Status::default()
    })
}

fn fields(metadata: mpris::Metadata) -> Value {
    json!({ "trackId": metadata.track_id, "url": metadata.url, "title": metadata.title,
        "lengthMicroseconds": metadata.length_microseconds })
}

fn expected_command(expected: &Value) -> Option<Command> {
    match expected["name"].as_str()? {
        "play" => Some(Command::Play),
        "pause" => Some(Command::Pause),
        "seek" => Some(Command::Seek(expected["seconds"].as_f64().unwrap())),
        "open" => Some(Command::Open(expected["path"].as_str().unwrap().into())),
        name => panic!("{name}"),
    }
}

#[test]
fn csharp_mpris_eslemesi() {
    let platform = if cfg!(windows) { "windows" } else { "unix" };
    let mut seen = 0;
    let mut skipped = 0;
    for (index, line) in include_str!("veri/mpris.jsonl").lines().enumerate() {
        let row: Value = serde_json::from_str(line).unwrap();
        let kind = row["tur"].as_str().unwrap();
        let input = &row["girdi"];
        let expected = &row["sonuc"];
        if input["os"].as_str().is_some_and(|os| os != platform) {
            skipped += 1;
            continue;
        }
        seen += 1;
        let s = |name: &str| input[name].as_str();
        let cwd = Path::new(s("cwd").unwrap_or(if cfg!(windows) { "C:/" } else { "/" }));
        let mut st = status(&input["status"]);
        let actual = match kind {
            "constants" => json!({
                "objectPath": mpris::OBJECT_PATH, "rootInterface": mpris::ROOT_INTERFACE,
                "playerInterface": mpris::PLAYER_INTERFACE, "propertiesInterface": mpris::PROPERTIES_INTERFACE,
                "introspectableInterface": mpris::INTROSPECTABLE_INTERFACE, "noTrack": mpris::NO_TRACK,
                "trackPrefix": mpris::TRACK_PREFIX, "desktopEntry": mpris::DESKTOP_ENTRY,
                "identity": mpris::IDENTITY, "switchVariable": mpris::SWITCH_VARIABLE,
                "uriSchemes": mpris::uri_schemes().collect::<Vec<_>>(), "mimeTypes": mpris::MIME_TYPES
            }),
            "enabled" => json!(mpris::enabled(
                input["linux"].as_bool().unwrap(),
                s("variable")
            )),
            "bus" => json!(mpris::bus_name(
                input["instance"].as_i64().map(|n| n as i32)
            )),
            "micro" => json!(mpris::microseconds(s("value").map(|n| n.parse().unwrap()))),
            "seconds" => {
                assert_eq!(
                    mpris::seconds(input["value"].as_i64().unwrap()),
                    expected.as_f64().unwrap()
                );
                continue;
            }
            "track" => json!(mpris::track_id(s("path"))),
            "url" => json!(mpris::url(s("path"), cwd)),
            "uri" => json!(mpris::path_from_uri(s("uri"))),
            "metadata" => json!({
                "playback": mpris::playback_status(st.as_ref()),
                "metadata": fields(mpris::metadata(st.as_ref(), cwd))
            }),
            "local" => {
                let url = mpris::url(s("relative"), cwd);
                let decoded = mpris::path_from_uri(url.as_deref());
                assert_eq!(
                    mpris::command("OpenUri", None, 0, url.as_deref()),
                    decoded.clone().map(Command::Open)
                );
                json!({ "url": url, "decoded": decoded })
            }
            "localMetadata" => fields(mpris::metadata(st.take().as_ref(), cwd)),
            "method" => json!(mpris::is_player_method(s("member").unwrap())),
            "command" => {
                let actual = mpris::command(
                    s("member").unwrap(),
                    st.as_ref(),
                    input["micros"].as_i64().unwrap(),
                    s("argument"),
                );
                assert_eq!(actual, expected_command(expected), "satır {}", index + 1);
                continue;
            }
            "change" => {
                let before = status(&input["before"]);
                let after = status(&input["after"]);
                json!({
                    "changed": mpris::changed(before.as_ref(), after.as_ref(), cwd),
                    "seeked": mpris::seeked(before.as_ref(), after.as_ref(), input["elapsed"].as_f64().unwrap())
                })
            }
            _ => panic!("{kind}"),
        };
        assert_eq!(&actual, expected, "satır {} ({kind})", index + 1);
    }
    assert_eq!(seen + skipped, 121);
    assert!(seen >= 115);
}

#[cfg(unix)]
#[test]
fn unix_dosya_yolu_ve_utf8() {
    let path = "file:///media/T%C3%BCrk%C3%A7e%20%231.mp4";
    assert_eq!(
        mpris::url(Some("Türkçe #1.mp4"), Path::new("/media")).as_deref(),
        Some(path)
    );
    assert_eq!(
        mpris::path_from_uri(Some(path)).as_deref(),
        Some("/media/Türkçe #1.mp4")
    );
}
