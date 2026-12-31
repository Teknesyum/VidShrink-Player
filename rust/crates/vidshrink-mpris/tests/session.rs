#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use async_trait::async_trait;
use futures_lite::StreamExt;
use vidshrink_instance::control::Reply;
use vidshrink_mpris::server::{Player, Server};
use vidshrink_mpris::{
    Command, INTROSPECTABLE_INTERFACE, OBJECT_PATH, PLAYER_INTERFACE, PROPERTIES_INTERFACE,
    ROOT_INTERFACE, Status, bus_name, track_id,
};
use zbus::{Connection, ObjectPath, OwnedVariant, Proxy, Variant};

const SOURCE: &str = "https://ornek.test/video.mp4";
const LIMIT: Duration = Duration::from_secs(5);

struct FakePlayer {
    status: Mutex<Status>,
    calls: Mutex<Vec<Command>>,
    raises: AtomicUsize,
}

impl FakePlayer {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            status: Mutex::new(Status {
                player_path: Some(SOURCE.into()),
                position_seconds: 10.0,
                duration_seconds: Some(60.0),
                ..Status::default()
            }),
            calls: Mutex::new(Vec::new()),
            raises: AtomicUsize::new(0),
        })
    }
}

#[async_trait]
impl Player for FakePlayer {
    async fn execute(&self, command: Command) -> Reply {
        let mut status = self.status.lock().unwrap();
        match &command {
            Command::Status => return Reply::success(status.clone()),
            Command::Play => status.playing = true,
            Command::Pause => status.playing = false,
            Command::Seek(seconds) => status.position_seconds = *seconds,
            Command::Open(path) if path == "https://ornek.test/fail.mp4" => {
                return Reply::failure("failed", None);
            }
            Command::Open(path) => {
                status.player_path = Some(path.clone());
                status.position_seconds = 0.0;
            }
            _ => panic!("MPRIS exposed a non-player command"),
        }
        self.calls.lock().unwrap().push(command);
        Reply::success(status.clone())
    }

    fn raise(&self) {
        self.raises.fetch_add(1, Ordering::Relaxed);
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn missing_or_invalid_bus_is_silent() {
    runtime().block_on(async {
        let player = FakePlayer::new();
        assert!(Server::start_on("", player.clone(), false).await.is_none());
        assert!(
            Server::start_on("not an address", player, false)
                .await
                .is_none()
        );
    });
}

#[test]
#[ignore = "dbus-run-session altında çalıştırılır"]
fn mpris_session_bus() {
    let Some(address) = std::env::var("DBUS_SESSION_BUS_ADDRESS")
        .ok()
        .filter(|v| !v.trim().is_empty())
    else {
        eprintln!("ATLANDI: DBUS_SESSION_BUS_ADDRESS yok. dbus-run-session altında çalıştırın.");
        return;
    };
    runtime().block_on(async {
        tokio::time::timeout(Duration::from_secs(20), verify(&address))
            .await
            .expect("oturum sınaması süre sınırını aştı");
    });
}

async fn verify(address: &str) {
    let fake = FakePlayer::new();
    let primary = Server::start_on(address, fake.clone(), false)
        .await
        .unwrap();
    assert_eq!(primary.bus_name(), bus_name(None));
    let secondary = Server::start_on(address, fake.clone(), false)
        .await
        .unwrap();
    assert_eq!(
        secondary.bus_name(),
        bus_name(Some(std::process::id() as i32))
    );
    assert!(secondary.shutdown().await);

    let client = Connection::session().await.unwrap();
    let root = Proxy::new(&client, primary.bus_name(), OBJECT_PATH, ROOT_INTERFACE)
        .await
        .unwrap();
    let player = Proxy::new(&client, primary.bus_name(), OBJECT_PATH, PLAYER_INTERFACE)
        .await
        .unwrap();
    let properties = Proxy::new(
        &client,
        primary.bus_name(),
        OBJECT_PATH,
        PROPERTIES_INTERFACE,
    )
    .await
    .unwrap();
    let introspect = Proxy::new(
        &client,
        primary.bus_name(),
        OBJECT_PATH,
        INTROSPECTABLE_INTERFACE,
    )
    .await
    .unwrap();
    let xml: String = introspect.call("Introspect", &()).await.unwrap();
    for method in [
        "Raise",
        "Quit",
        "Play",
        "Pause",
        "PlayPause",
        "Stop",
        "Next",
        "Previous",
        "Seek",
        "SetPosition",
        "OpenUri",
    ] {
        assert!(
            xml.contains(&format!("<method name=\"{method}\"")),
            "{method}: {xml}"
        );
    }
    for signal in ["Seeked", "PropertiesChanged"] {
        assert!(
            xml.contains(&format!("<signal name=\"{signal}\"")),
            "{signal}: {xml}"
        );
    }

    let root_props: HashMap<String, OwnedVariant> =
        properties.call("GetAll", &ROOT_INTERFACE).await.unwrap();
    let player_props: HashMap<String, OwnedVariant> =
        properties.call("GetAll", &PLAYER_INTERFACE).await.unwrap();
    assert_eq!(root_props.len(), 7);
    assert_eq!(player_props.len(), 13);
    assert_eq!(
        root.get_property::<String>("DesktopEntry").await.unwrap(),
        "vidshrink-player"
    );
    for property in ["CanPlay", "CanPause", "CanSeek", "CanControl"] {
        assert!(
            player.get_property::<bool>(property).await.unwrap(),
            "{property}"
        );
    }
    assert_eq!(
        player.get_property::<i64>("Position").await.unwrap(),
        10_000_000
    );
    let metadata: HashMap<String, OwnedVariant> = player.get_property("Metadata").await.unwrap();
    assert_eq!(metadata.len(), 4);
    let track = ObjectPath::try_from(track_id(Some(SOURCE))).unwrap();
    let wire_id = ObjectPath::try_from(metadata["mpris:trackid"].try_clone().unwrap()).unwrap();
    assert_eq!(wire_id, track);
    assert_eq!(
        String::try_from(metadata["xesam:url"].try_clone().unwrap()).unwrap(),
        SOURCE
    );

    for property in ["Rate", "Volume"] {
        properties
            .call::<_, _, ()>("Set", &(PLAYER_INTERFACE, property, Variant::from(0.5_f64)))
            .await
            .unwrap();
        assert_eq!(player.get_property::<f64>(property).await.unwrap(), 1.0);
    }
    root.call::<_, _, ()>("Raise", &()).await.unwrap();
    root.call::<_, _, ()>("Quit", &()).await.unwrap();
    assert_eq!(fake.raises.load(Ordering::Relaxed), 1);

    let mut changes = properties
        .receive_signal("PropertiesChanged")
        .await
        .unwrap();
    let mut jumps = player.receive_signal("Seeked").await.unwrap();
    player.call::<_, _, ()>("Play", &()).await.unwrap();
    tokio::time::timeout(LIMIT, async {
        loop {
            let message = changes.next().await.unwrap();
            let (face, values, invalidated): (String, HashMap<String, OwnedVariant>, Vec<String>) =
                message.body().deserialize().unwrap();
            assert_eq!(face, PLAYER_INTERFACE);
            assert!(!values.contains_key("Position"));
            assert!(invalidated.is_empty());
            if values.get("PlaybackStatus").is_some_and(|value| {
                String::try_from(value.try_clone().unwrap()).unwrap() == "Playing"
            }) {
                assert!(values.contains_key("CanSeek"));
                break;
            }
        }
    })
    .await
    .unwrap();
    player
        .call::<_, _, ()>("Seek", &2_000_000_i64)
        .await
        .unwrap();
    let jump = tokio::time::timeout(LIMIT, jumps.next())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(jump.body().deserialize::<i64>().unwrap(), 12_000_000);

    let foreign = ObjectPath::try_from(track_id(Some("foreign"))).unwrap();
    player
        .call::<_, _, ()>("SetPosition", &(foreign, 15_000_000_i64))
        .await
        .unwrap();
    player
        .call::<_, _, ()>("SetPosition", &(track, 25_000_000_i64))
        .await
        .unwrap();
    let jump = tokio::time::timeout(LIMIT, jumps.next())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(jump.body().deserialize::<i64>().unwrap(), 25_000_000);
    for method in ["Next", "Previous", "PlayPause", "Pause", "Stop"] {
        player.call::<_, _, ()>(method, &()).await.unwrap();
    }

    for rejected in ["mailto:ornek@ornek.test", "https://ornek.test/fail.mp4"] {
        let error = player
            .call::<_, _, ()>("OpenUri", &rejected)
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("org.freedesktop.DBus.Error.InvalidArgs"),
            "{error}"
        );
    }
    let opened = "https://ornek.test/second.mp4";
    player.call::<_, _, ()>("OpenUri", &opened).await.unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            Command::Play,
            Command::Seek(12.0),
            Command::Seek(25.0),
            Command::Pause,
            Command::Pause,
            Command::Pause,
            Command::Open(opened.into())
        ]
    );
    let name = primary.bus_name().to_owned();
    assert!(
        tokio::time::timeout(Duration::from_secs(2), primary.shutdown())
            .await
            .unwrap()
    );
    let bus = Proxy::new(
        &client,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .await
    .unwrap();
    tokio::time::timeout(LIMIT, async {
        loop {
            let owned: bool = bus.call("NameHasOwner", &name).await.unwrap();
            if !owned {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}
