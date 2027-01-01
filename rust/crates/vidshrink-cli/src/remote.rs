use vidshrink_core::sayi::bicim;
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
                return Err(format!("bilinmeyen seçenek: {other}"));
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
    format!("bilinmeyen denetim işi: {action}; kayit-baslat, kayit-durdur ya da durum yazın")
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
        Some(errors::DISABLED) => {
            "pencerenin denetim kanalı kapalı; VidShrink'i --denetim-kanali ile başlatın".into()
        }
        Some(errors::UNREACHABLE) => "açık bir VidShrink penceresi yanıt vermedi".into(),
        Some(errors::UNSUPPORTED) => {
            "açık VidShrink penceresi denetim komutları için çok eski".into()
        }
        Some(errors::BUSY) => format!("pencere meşgul: {detail}"),
        _ => format!("pencere komutu reddetti: {detail}"),
    }
}

pub fn status_lines(status: &Status) -> Vec<String> {
    let recorder = match status.recorder {
        RecorderState::Idle => "boşta",
        RecorderState::Countdown => "geri sayıyor",
        RecorderState::Running => "kaydediyor",
        RecorderState::Paused => "duraklatıldı",
    };
    let mut lines = vec![format!("kaydedici: {recorder}")];
    if let Some(last) = &status.last_recording_path {
        lines.push(format!("son kayıt: {last}"));
    }
    if let Some(media) = &status.player_path {
        lines.push(format!(
            "oynatıcı: {media}, {} sn ({})",
            bicim(status.position_seconds, "0.0"),
            if status.playing {
                "oynuyor"
            } else {
                "duraklatıldı"
            }
        ));
    }
    if status.encoding {
        lines.push("bir kodlama sürüyor".into());
    }
    lines
}
