use crate::text::{number, pick};
use vidshrink_instance::channel::default_channel;
use vidshrink_instance::control::{
    self, CONNECT_TIMEOUT, Command, REPLY_TIMEOUT, RecorderState, Reply, Request, Status, errors,
};

#[derive(Debug, Clone, PartialEq)]
pub struct RemoteRequest {
    pub command: Command,
    pub json: bool,
}

pub fn parse(args: &[String]) -> Result<RemoteRequest, String> {
    let mut command = None;
    let mut json = false;
    for arg in args {
        let found = match arg.as_str() {
            "--json" => {
                json = true;
                continue;
            }
            "kayit-baslat" | "record-start" => Command::RecordStart,
            "kayit-durdur" | "record-stop" => Command::RecordStop,
            "durum" | "status" => Command::Status,
            other if other.starts_with('-') => {
                return Err(say!(
                    "bilinmeyen seçenek: {other}",
                    "unknown option: {other}"
                ));
            }
            other => return Err(unknown(other)),
        };
        if command.replace(found).is_some() {
            return Err(unknown(arg));
        }
    }
    let command = command.ok_or_else(|| unknown("-"))?;
    Ok(RemoteRequest { command, json })
}

fn unknown(action: &str) -> String {
    say!(
        "bilinmeyen denetim işi: {action}; kayit-baslat, kayit-durdur ya da durum yazın",
        "unknown control action: {action}; use record-start, record-stop or status"
    )
}

pub fn send(command: Command) -> Reply {
    control::send(
        &default_channel(),
        &Request::from(command),
        CONNECT_TIMEOUT,
        REPLY_TIMEOUT,
    )
}

pub fn error_text(reply: &Reply) -> String {
    let error = reply.error.as_deref();
    let detail = reply.detail.as_deref().or(error).unwrap_or("-");
    match error {
        Some(errors::DISABLED) => pick(
            "pencerenin denetim kanalı kapalı; VidShrink'i --denetim-kanali ile başlatın",
            "the window's control channel is off; start VidShrink with --control-channel",
        )
        .into(),
        Some(errors::UNREACHABLE) => pick(
            "açık bir VidShrink penceresi yanıt vermedi",
            "no open VidShrink window answered",
        )
        .into(),
        Some(errors::UNSUPPORTED) => pick(
            "açık VidShrink penceresi denetim komutları için çok eski",
            "the open VidShrink window is too old for control commands",
        )
        .into(),
        Some(errors::BUSY) => say!("pencere meşgul: {detail}", "the window is busy: {detail}"),
        _ => say!(
            "pencere komutu reddetti: {detail}",
            "the window refused the command: {detail}"
        ),
    }
}

pub fn status_lines(status: &Status) -> Vec<String> {
    let recorder = match status.recorder {
        RecorderState::Idle => pick("boşta", "idle"),
        RecorderState::Countdown => pick("geri sayıyor", "counting down"),
        RecorderState::Running => pick("kaydediyor", "recording"),
        RecorderState::Paused => pick("duraklatıldı", "paused"),
    };
    let mut lines = vec![say!("kaydedici: {recorder}", "recorder: {recorder}")];
    if let Some(last) = &status.last_recording_path {
        lines.push(say!("son kayıt: {last}", "last recording: {last}"));
    }
    if let Some(media) = &status.player_path {
        lines.push(say!(
            "oynatıcı: {media}, {} sn ({})",
            "player: {media}, {} s ({})",
            number(status.position_seconds, "0.0"),
            if status.playing {
                "oynuyor"
            } else {
                pick("duraklatıldı", "paused")
            }
        ));
    }
    if status.encoding {
        lines.push(pick("bir kodlama sürüyor", "an encode is running").into());
    }
    lines
}
