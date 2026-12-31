use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tokio::{sync::Mutex, task::JoinHandle, time::timeout};
use vidshrink_instance::control::Reply;
use zbus::connection::Builder;
use zbus::fdo::{self, RequestNameFlags, RequestNameReply};
use zbus::object_server::SignalEmitter;
use zbus::{Connection, ObjectPath, Variant, interface};

use crate::{
    Command, DESKTOP_ENTRY, IDENTITY, METADATA, MIME_TYPES, OBJECT_PATH, PLAYBACK_STATUS,
    PLAYER_INTERFACE, PROPERTIES_INTERFACE, SWITCH_VARIABLE, Status, bus_name, changed, command,
    enabled, loaded, metadata, microseconds, playback_status, seeked, uri_schemes,
};

const START_LIMIT: Duration = Duration::from_secs(2);
const CALL_LIMIT: Duration = Duration::from_secs(2);
const CLOSE_LIMIT: Duration = Duration::from_secs(1);
const POLL_INTERVAL: Duration = Duration::from_secs(1);

#[async_trait]
pub trait Player: Send + Sync + 'static {
    async fn execute(&self, command: Command) -> Reply;

    fn raise(&self) {}
}

pub struct Server {
    connection: Option<Connection>,
    poll: JoinHandle<()>,
    name: String,
}

impl Server {
    pub async fn start(player: Arc<dyn Player>, secondary: bool) -> Option<Self> {
        let switch = std::env::var(SWITCH_VARIABLE).ok();
        if !enabled(true, switch.as_deref()) {
            return None;
        }
        let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok()?;
        Self::start_on(&address, player, secondary).await
    }

    pub async fn start_on(address: &str, player: Arc<dyn Player>, secondary: bool) -> Option<Self> {
        if address.trim().is_empty() {
            return None;
        }
        tokio::runtime::Handle::try_current().ok()?;
        timeout(START_LIMIT, Self::connect(address, player, secondary))
            .await
            .ok()
            .flatten()
    }

    async fn connect(address: &str, player: Arc<dyn Player>, secondary: bool) -> Option<Self> {
        let state = Arc::new(State {
            player,
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            last: Mutex::new((None, Instant::now())),
        });
        let connection = Builder::address(address)
            .serve_at(OBJECT_PATH, Root(state.clone()))
            .serve_at(OBJECT_PATH, PlayerInterface(state.clone()))
            .build()
            .await
            .ok()?;
        let flags = RequestNameFlags::DO_NOT_QUEUE;
        let mut name = bus_name(None);
        let primary = if secondary {
            false
        } else {
            match connection
                .request_name_with_flags(name.as_str(), flags)
                .await
            {
                Ok(reply) => owns(reply),
                Err(zbus::Error::NameTaken) => false,
                Err(_) => return None,
            }
        };
        if !primary {
            name = bus_name(Some(std::process::id() as i32));
            if !owns(
                connection
                    .request_name_with_flags(name.as_str(), flags)
                    .await
                    .ok()?,
            ) {
                return None;
            }
        }
        let emitter = SignalEmitter::new(&connection, OBJECT_PATH).ok()?;
        let poll = tokio::spawn(async move {
            let _ = timeout(CALL_LIMIT, state.refresh(&emitter, false)).await;
            while timeout(POLL_INTERVAL, emitter.connection().closed())
                .await
                .is_err()
            {
                let _ = timeout(CALL_LIMIT, state.refresh(&emitter, false)).await;
            }
        });
        Some(Self {
            connection: Some(connection),
            poll,
            name,
        })
    }

    pub fn bus_name(&self) -> &str {
        &self.name
    }

    pub async fn shutdown(mut self) -> bool {
        self.poll.abort();
        if let Some(connection) = self.connection.take() {
            return matches!(timeout(CLOSE_LIMIT, connection.close()).await, Ok(Ok(())));
        }
        true
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.poll.abort();
    }
}

fn owns(reply: RequestNameReply) -> bool {
    matches!(
        reply,
        RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner
    )
}

type MetadataMap = HashMap<&'static str, Variant<'static>>;

fn metadata_value(metadata: crate::Metadata) -> MetadataMap {
    let mut result = MetadataMap::new();
    let track_id = ObjectPath::try_from(metadata.track_id).expect("generated MPRIS path");
    result.insert("mpris:trackid", track_id.into());
    if metadata.length_microseconds > 0 {
        result.insert("mpris:length", metadata.length_microseconds.into());
    }
    if let Some(url) = metadata.url {
        result.insert("xesam:url", url.into());
    }
    if let Some(title) = metadata.title {
        result.insert("xesam:title", title.into());
    }
    result
}

#[derive(PartialEq, Eq)]
struct Capabilities {
    play: bool,
    seek: bool,
}

fn capabilities(status: Option<&Status>) -> Capabilities {
    let status = loaded(status);
    Capabilities {
        play: status.is_some(),
        seek: status
            .and_then(|s| s.duration_seconds)
            .is_some_and(|seconds| seconds > 0.0),
    }
}

struct State {
    player: Arc<dyn Player>,
    cwd: PathBuf,
    last: Mutex<(Option<Status>, Instant)>,
}

impl State {
    async fn execute(&self, command: Command) -> Option<Reply> {
        timeout(CALL_LIMIT, self.player.execute(command)).await.ok()
    }

    async fn status(&self) -> Option<Status> {
        self.execute(Command::Status)
            .await
            .filter(|reply| reply.ok)?
            .status
    }

    async fn refresh(&self, emitter: &SignalEmitter<'_>, force_seek: bool) {
        let mut last = self.last.lock().await;
        let now = self.status().await;
        let timestamp = Instant::now();
        let before = last.0.as_ref();
        let after = now.as_ref();
        let caps = capabilities(after);
        let names = changed(before, after, &self.cwd);
        if !names.is_empty() || caps != capabilities(before) {
            let mut values: MetadataMap = HashMap::from([
                ("CanPlay", caps.play.into()),
                ("CanPause", caps.play.into()),
                ("CanSeek", caps.seek.into()),
            ]);
            if names.contains(&PLAYBACK_STATUS) {
                values.insert(PLAYBACK_STATUS, playback_status(after).into());
            }
            if names.contains(&METADATA) {
                values.insert(METADATA, metadata_value(metadata(after, &self.cwd)).into());
            }
            let _ = emitter
                .emit(
                    PROPERTIES_INTERFACE,
                    "PropertiesChanged",
                    &(PLAYER_INTERFACE, values, Vec::<&str>::new()),
                )
                .await;
        }
        if let Some(after) = loaded(after)
            && (force_seek
                || seeked(
                    before,
                    Some(after),
                    timestamp.duration_since(last.1).as_secs_f64(),
                ))
        {
            let _ =
                PlayerInterface::seeked(emitter, microseconds(Some(after.position_seconds))).await;
        }
        *last = (now, timestamp);
    }

    async fn dispatch(
        &self,
        emitter: &SignalEmitter<'_>,
        member: &str,
        micros: i64,
        arg: Option<&str>,
    ) -> fdo::Result<()> {
        let status = self.status().await;
        let action = command(member, status.as_ref(), micros, arg);
        if let Some(action) = action {
            let force_seek = matches!(action, Command::Seek(_));
            let reply = self.execute(action).await;
            if member == "OpenUri" && !reply.as_ref().is_some_and(|reply| reply.ok) {
                return Err(fdo::Error::InvalidArgs(
                    reply
                        .and_then(|reply| reply.error)
                        .unwrap_or_else(|| member.into()),
                ));
            }
            let _ = timeout(CALL_LIMIT, self.refresh(emitter, force_seek)).await;
        } else if member == "OpenUri" {
            return Err(fdo::Error::InvalidArgs(member.into()));
        }
        Ok(())
    }
}

struct Root(Arc<State>);

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        self.0.player.raise();
    }
    fn quit(&self) {}
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        IDENTITY
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        DESKTOP_ENTRY
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<&str> {
        uri_schemes().collect()
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> &[&str] {
        MIME_TYPES
    }
}

struct PlayerInterface(Arc<State>);

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl PlayerInterface {
    fn next(&self) {}
    fn previous(&self) {}

    async fn play(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> fdo::Result<()> {
        self.0.dispatch(&emitter, "Play", 0, None).await
    }

    async fn pause(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> fdo::Result<()> {
        self.0.dispatch(&emitter, "Pause", 0, None).await
    }

    async fn play_pause(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.0.dispatch(&emitter, "PlayPause", 0, None).await
    }

    async fn stop(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> fdo::Result<()> {
        self.0.dispatch(&emitter, "Stop", 0, None).await
    }

    async fn seek(
        &self,
        offset: i64,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.0.dispatch(&emitter, "Seek", offset, None).await
    }

    async fn set_position(
        &self,
        track_id: ObjectPath<'_>,
        position: i64,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.0
            .dispatch(&emitter, "SetPosition", position, Some(track_id.as_str()))
            .await
    }

    async fn open_uri(
        &self,
        uri: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.0.dispatch(&emitter, "OpenUri", 0, Some(uri)).await
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    async fn playback_status(&self) -> &str {
        playback_status(self.0.status().await.as_ref())
    }
    #[zbus(property)]
    async fn metadata(&self) -> MetadataMap {
        metadata_value(metadata(self.0.status().await.as_ref(), &self.0.cwd))
    }
    #[zbus(property(emits_changed_signal = "false"))]
    async fn position(&self) -> i64 {
        microseconds(self.0.status().await.map(|s| s.position_seconds))
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn set_rate(&self, _rate: f64) {}
    #[zbus(property(emits_changed_signal = "false"))]
    fn volume(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn set_volume(&self, _volume: f64) {}
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }
    #[zbus(property)]
    async fn can_play(&self) -> bool {
        capabilities(self.0.status().await.as_ref()).play
    }
    #[zbus(property)]
    async fn can_pause(&self) -> bool {
        self.can_play().await
    }
    #[zbus(property)]
    async fn can_seek(&self) -> bool {
        capabilities(self.0.status().await.as_ref()).seek
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}
