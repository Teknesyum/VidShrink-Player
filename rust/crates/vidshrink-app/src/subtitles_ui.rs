use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use vidshrink_core::media::StreamKind;
use vidshrink_core::subtitles::extraction::{self, ExtractionError};
use vidshrink_ffmpeg::tools::{self, Cancel, ToolError, Tools};
use vidshrink_subtitles::{
    FileSessionStore, OpenSubtitles, SubtitleCandidate, SubtitleDownload, SubtitleOutcome,
    SubtitleQuery, SubtitleSearch, WebTransport,
};

static TEMP_SEQ: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractStatus {
    Running,
    Done(PathBuf),
    Canceled,
    Failed(String),
}

pub struct SubtitleExtractHandle {
    cancel: Cancel,
    status: Arc<Mutex<ExtractStatus>>,
}

impl SubtitleExtractHandle {
    pub fn start(media: PathBuf, ordinal: usize) -> Self {
        let cancel = Cancel::default();
        let status = Arc::new(Mutex::new(ExtractStatus::Running));
        let bg_cancel = cancel.clone();
        let bg_status = Arc::clone(&status);
        let _ = thread::Builder::new()
            .name("vidshrink-sub-extract".to_string())
            .spawn(move || {
                let next = match extract_embedded_subtitle(&media, ordinal, &bg_cancel) {
                    Ok(path) => ExtractStatus::Done(path),
                    Err(ExtractFailure::Canceled) => ExtractStatus::Canceled,
                    Err(ExtractFailure::Message(msg)) => ExtractStatus::Failed(msg),
                };
                *bg_status.lock().unwrap_or_else(|e| e.into_inner()) = next;
            });
        Self { cancel, status }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> ExtractStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Drop for SubtitleExtractHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractFailure {
    Canceled,
    Message(String),
}

pub fn unique_subtitle_output(media: &Path, lang: Option<&str>, ext: &str) -> PathBuf {
    let dir = media.parent().unwrap_or_else(|| Path::new("."));
    let stem = media
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "subtitle".to_string());
    let clean_lang: String = lang
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let base = if clean_lang.is_empty() {
        stem
    } else {
        format!("{stem}.{clean_lang}")
    };
    let mut candidate = dir.join(format!("{base}{ext}"));
    let mut index = 2usize;
    while candidate.exists() {
        candidate = dir.join(format!("{base}_{index}{ext}"));
        index += 1;
    }
    candidate
}

fn temp_subtitle_path(dir: &Path, ext: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".vidshrink-sub-{}-{seq}{ext}", std::process::id()))
}

pub fn extract_embedded_subtitle(
    media: &Path,
    ordinal: usize,
    cancel: &Cancel,
) -> Result<PathBuf, ExtractFailure> {
    if cancel.is_canceled() {
        return Err(ExtractFailure::Canceled);
    }
    let tools = Tools::locate(None).map_err(|e| ExtractFailure::Message(e.to_string()))?;
    let info = vidshrink_ffmpeg::probe_media(&tools, media, false, cancel).map_err(|e| {
        if cancel.is_canceled() {
            ExtractFailure::Canceled
        } else {
            ExtractFailure::Message(e.to_string())
        }
    })?;
    let stream = extraction::track(&info, ordinal).ok_or_else(|| {
        ExtractFailure::Message(crate::i18n::tr("rust.ui.subtitles.extract_none"))
    })?;
    let ext = extraction::extension(&stream.codec).ok_or_else(|| {
        ExtractFailure::Message(crate::i18n::tr_fmt(
            "rust.ui.subtitles.extract_not_text",
            &[&stream.codec],
        ))
    })?;

    let dir = media.parent().unwrap_or_else(|| Path::new("."));
    let temp = temp_subtitle_path(dir, ext);
    let temp_str = temp.to_string_lossy().into_owned();
    let args = extraction::build(&info, ordinal, &temp_str).map_err(|e| match e {
        ExtractionError::NoTrack(_) => {
            ExtractFailure::Message(crate::i18n::tr("rust.ui.subtitles.extract_none"))
        }
        ExtractionError::NotText(codec) => ExtractFailure::Message(crate::i18n::tr_fmt(
            "rust.ui.subtitles.extract_not_text",
            &[&codec],
        )),
    })?;

    let run_res = tools::run(&tools.ffmpeg, &args, Some(Duration::from_secs(120)), cancel);
    match run_res {
        Ok(captured) if captured.code == 0 && temp.is_file() => {
            if cancel.is_canceled() {
                let _ = fs::remove_file(&temp);
                return Err(ExtractFailure::Canceled);
            }
            let final_path = unique_subtitle_output(media, stream.language.as_deref(), ext);
            if let Err(err) = fs::rename(&temp, &final_path) {
                let _ = fs::remove_file(&temp);
                return Err(ExtractFailure::Message(err.to_string()));
            }
            Ok(final_path)
        }
        Ok(captured) => {
            let _ = fs::remove_file(&temp);
            Err(ExtractFailure::Message(format!(
                "ffmpeg ({}): {}",
                captured.code,
                captured.err().lines().last().unwrap_or_default()
            )))
        }
        Err(ToolError::Canceled) => {
            let _ = fs::remove_file(&temp);
            Err(ExtractFailure::Canceled)
        }
        Err(err) => {
            let _ = fs::remove_file(&temp);
            Err(ExtractFailure::Message(err.to_string()))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddedSubtitleTrack {
    pub ordinal: usize,
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub extractable: bool,
}

impl EmbeddedSubtitleTrack {
    pub fn display_label(&self) -> String {
        let mut parts = vec![format!("#{}", self.ordinal + 1)];
        if let Some(ref lang) = self.language
            && !lang.trim().is_empty()
        {
            parts.push(lang.trim().to_string());
        }
        if let Some(ref title) = self.title
            && !title.trim().is_empty()
        {
            parts.push(title.trim().to_string());
        }
        format!("{} ({})", parts.join(" · "), self.codec)
    }
}

pub fn embedded_subtitles_from_info(
    info: &vidshrink_core::media::MediaInfo,
) -> Vec<EmbeddedSubtitleTrack> {
    info.streams
        .iter()
        .filter(|s| s.kind == StreamKind::Subtitle)
        .enumerate()
        .map(|(ordinal, s)| EmbeddedSubtitleTrack {
            ordinal,
            codec: s.codec.clone(),
            language: s.language.clone(),
            title: s.title.clone(),
            extractable: extraction::extension(&s.codec).is_some(),
        })
        .collect()
}

pub fn list_embedded_subtitles(
    media: &Path,
    cancel: &Cancel,
) -> Result<Vec<EmbeddedSubtitleTrack>, String> {
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let info =
        vidshrink_ffmpeg::probe_media(&tools, media, false, cancel).map_err(|e| e.to_string())?;
    Ok(embedded_subtitles_from_info(&info))
}

#[cfg(test)]
pub fn subtitle_stream_count(info: &vidshrink_core::media::MediaInfo) -> usize {
    info.streams
        .iter()
        .filter(|s| s.kind == StreamKind::Subtitle)
        .count()
}

pub fn parse_languages(raw: &str) -> Vec<String> {
    raw.split([',', ';', ' '])
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn open_subtitles_client(settings_file: &Path, api_key: &str, version: &str) -> OpenSubtitles {
    OpenSubtitles::new(
        Box::new(WebTransport::new()),
        Box::new(FileSessionStore::beside(settings_file)),
        api_key,
        version,
    )
}

pub fn localize_subtitle_outcome(outcome: SubtitleOutcome, retry_after: i32) -> String {
    match outcome {
        SubtitleOutcome::Ok => String::new(),
        SubtitleOutcome::NoKey => crate::i18n::tr("player.subtitle.download.nokey"),
        SubtitleOutcome::BadKey => crate::i18n::tr("player.subtitle.download.badkey"),
        SubtitleOutcome::BadLogin => crate::i18n::tr("player.subtitle.download.badlogin"),
        SubtitleOutcome::NeedAccount => crate::i18n::tr("player.subtitle.download.needaccount"),
        SubtitleOutcome::NoResult => crate::i18n::tr("player.subtitle.download.noresult"),
        SubtitleOutcome::QuotaExceeded => crate::i18n::tr("player.subtitle.download.quota"),
        SubtitleOutcome::RateLimited if retry_after > 0 => crate::i18n::tr_fmt(
            "player.subtitle.download.toofast.wait",
            &[&retry_after.to_string()],
        ),
        SubtitleOutcome::RateLimited => crate::i18n::tr("player.subtitle.download.toofast"),
        SubtitleOutcome::NetworkError => crate::i18n::tr("player.subtitle.download.offline"),
        SubtitleOutcome::LinkExpired => crate::i18n::tr("player.subtitle.download.expired"),
        SubtitleOutcome::WriteError => crate::i18n::tr("player.subtitle.download.writefail"),
    }
}

pub fn search_subtitles_for_media(
    settings_file: &Path,
    api_key: &str,
    version: &str,
    media: &Path,
    languages_raw: &str,
    cancel: &AtomicBool,
) -> SubtitleSearch {
    let client = open_subtitles_client(settings_file, api_key, version);
    let name = media
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let query = SubtitleQuery {
        movie_hash: vidshrink_core::subtitles::movie_hash::of_file(media),
        name,
        languages: parse_languages(languages_raw),
    };
    client.search(&query, cancel)
}

pub fn download_subtitle_for_media(
    settings_file: &Path,
    api_key: &str,
    version: &str,
    candidate: &SubtitleCandidate,
    media: &Path,
    cancel: &AtomicBool,
) -> SubtitleDownload {
    let client = open_subtitles_client(settings_file, api_key, version);
    client.download(candidate, media, cancel)
}

#[derive(Default)]
pub struct SubtitlesOnlineState {
    pub searching: bool,
    pub downloading: bool,
    pub candidates_for: Option<PathBuf>,
    pub signing_in: bool,
    pub candidates: Vec<SubtitleCandidate>,
    pub notice: Option<String>,
    pub cancel: Arc<AtomicBool>,
    pub api_key_editing: bool,
    pub api_key_text: String,
    pub username_editing: bool,
    pub username_text: String,
    pub password_editing: bool,
    pub password_text: String,
    pub languages_editing: bool,
    pub languages_text: String,
    pub account_notice: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use vidshrink_subtitles::{MemorySessionStore, NetworkError, Request, Response, Transport};

    struct FakeTransport {
        responses: Mutex<VecDeque<Result<Response, NetworkError>>>,
    }

    impl FakeTransport {
        fn new(items: Vec<Result<Response, NetworkError>>) -> Self {
            Self {
                responses: Mutex::new(items.into()),
            }
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, _request: Request) -> Result<Response, NetworkError> {
            self.responses
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()
                .unwrap_or_else(|| Err(NetworkError("offline".into())))
        }
    }

    #[test]
    fn unique_subtitle_output_never_overwrites_existing() {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-sub-unique-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let media = dir.join("film.mkv");
        fs::write(&media, b"v").expect("write media");

        let first = unique_subtitle_output(&media, Some("tur"), ".srt");
        assert_eq!(first, dir.join("film.tur.srt"));
        fs::write(&first, b"1").expect("write first");

        let second = unique_subtitle_output(&media, Some("tur"), ".srt");
        assert_eq!(second, dir.join("film.tur_2.srt"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_embedded_subtitle_creates_srt_avoids_overwrite_and_cancel_leaves_no_partial() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-sub-extract-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");

        let srt = dir.join("src.srt");
        fs::write(
            &srt,
            "1\n00:00:00,000 --> 00:00:00,800\nMerhaba VidShrink\n",
        )
        .expect("write srt");
        let mkv = dir.join("sample.mkv");
        let args = vec![
            "-y".to_string(),
            "-f".to_string(),
            "lavfi".to_string(),
            "-i".to_string(),
            "color=c=black:s=160x90:d=1:r=10".to_string(),
            "-i".to_string(),
            srt.to_string_lossy().into_owned(),
            "-c:v".to_string(),
            "libx264".to_string(),
            "-c:s".to_string(),
            "srt".to_string(),
            "-metadata:s:s:0".to_string(),
            "language=tur".to_string(),
            mkv.to_string_lossy().into_owned(),
        ];
        let cancel = Cancel::default();
        let built = tools::run(&tools.ffmpeg, &args, Some(Duration::from_secs(30)), &cancel)
            .expect("mux mkv");
        assert_eq!(built.code, 0, "ffmpeg mux failed: {}", built.err());

        let info = vidshrink_ffmpeg::probe_media(&tools, &mkv, false, &cancel).expect("probe");
        assert_eq!(subtitle_stream_count(&info), 1);

        let out1 = extract_embedded_subtitle(&mkv, 0, &cancel).expect("extract 1");
        assert!(out1.is_file());
        let text1 = fs::read_to_string(&out1).expect("read out1");
        assert!(text1.contains("Merhaba VidShrink"), "{text1}");

        let out2 = extract_embedded_subtitle(&mkv, 0, &cancel).expect("extract 2");
        assert_ne!(out1, out2);
        assert!(out2.is_file());

        let canceled = Cancel::default();
        canceled.cancel();
        let err = extract_embedded_subtitle(&mkv, 0, &canceled).expect_err("must cancel");
        assert_eq!(err, ExtractFailure::Canceled);
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .expect("readdir")
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(".vidshrink-sub-")
            })
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn opensubtitles_without_key_and_password_masking_and_non_overwriting_download() {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-osub-test-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let media = dir.join("movie.mp4");
        fs::write(&media, b"fake-video").expect("write media");
        let cancel = AtomicBool::new(false);

        let unconfigured = OpenSubtitles::new(
            Box::new(FakeTransport::new(Vec::new())),
            Box::new(MemorySessionStore::default()),
            "",
            "0.1.0",
        );
        assert!(!unconfigured.is_configured());
        let no_key_search = unconfigured.search(
            &SubtitleQuery {
                movie_hash: None,
                name: "movie".into(),
                languages: vec!["tr".into()],
            },
            &cancel,
        );
        assert_eq!(no_key_search.outcome, SubtitleOutcome::NoKey);
        assert!(!localize_subtitle_outcome(SubtitleOutcome::NoKey, 0).is_empty());

        let secret = "SuperSecretPass99!";
        let bad_login_client = OpenSubtitles::new(
            Box::new(FakeTransport::new(vec![Ok(Response {
                status: 401,
                body: format!("rejected password {secret}").into_bytes(),
                retry_after: None,
            })])),
            Box::new(MemorySessionStore::default()),
            "user-api-key",
            "0.1.0",
        );
        let login = bad_login_client.login("alice", secret, &cancel);
        assert_eq!(login.outcome, SubtitleOutcome::BadLogin);
        assert!(!login.detail.contains(secret));

        let dl_client = OpenSubtitles::new(
            Box::new(FakeTransport::new(vec![
                Ok(Response {
                    status: 200,
                    body: br#"{"link":"https://example.invalid/sub.srt","remaining":19}"#.to_vec(),
                    retry_after: None,
                }),
                Ok(Response {
                    status: 200,
                    body: b"1\n00:00:01,000 --> 00:00:02,000\nHello\n".to_vec(),
                    retry_after: None,
                }),
                Ok(Response {
                    status: 200,
                    body: br#"{"link":"https://example.invalid/sub2.srt","remaining":18}"#.to_vec(),
                    retry_after: None,
                }),
                Ok(Response {
                    status: 200,
                    body: b"1\n00:00:01,000 --> 00:00:02,000\nHello 2\n".to_vec(),
                    retry_after: None,
                }),
            ])),
            Box::new(FileSessionStore::beside(&dir.join("settings-v2.json"))),
            "user-api-key",
            "0.1.0",
        );
        let cand = SubtitleCandidate {
            file_id: 42,
            language: "tr".into(),
            release: "Sample".into(),
            file_name: "sample.srt".into(),
            download_count: 10,
            hash_match: false,
        };
        let dl1 = dl_client.download(&cand, &media, &cancel);
        assert_eq!(dl1.outcome, SubtitleOutcome::Ok);
        let p1 = dl1.path.expect("path 1");
        assert!(p1.is_file());
        assert_eq!(p1.parent(), Some(dir.as_path()));

        let dl2 = dl_client.download(&cand, &media, &cancel);
        assert_eq!(dl2.outcome, SubtitleOutcome::Ok);
        let p2 = dl2.path.expect("path 2");
        assert!(p2.is_file());
        assert_ne!(p1, p2);

        assert_eq!(parse_languages("tr, en ; de"), vec!["tr", "en", "de"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn embedded_subtitles_lists_multiple_tracks_with_language_and_title() {
        let mk_stream =
            |index: i32, kind: StreamKind, codec: &str, lang: Option<&str>, title: Option<&str>| {
                vidshrink_core::media::SourceStream {
                    index,
                    kind,
                    codec: codec.into(),
                    language: lang.map(str::to_owned),
                    is_default: false,
                    is_forced: false,
                    channels: 0,
                    sample_rate: 0,
                    bitrate_bps: 0,
                    bytes: 0,
                    is_attached_picture: false,
                    title: title.map(str::to_owned),
                }
            };
        let info = vidshrink_core::media::MediaInfo {
            streams: vec![
                mk_stream(0, StreamKind::Video, "h264", None, None),
                mk_stream(
                    1,
                    StreamKind::Subtitle,
                    "subrip",
                    Some("tur"),
                    Some("Türkçe"),
                ),
                mk_stream(
                    2,
                    StreamKind::Subtitle,
                    "hdmv_pgs_subtitle",
                    Some("eng"),
                    Some("English PGS"),
                ),
            ],
            ..Default::default()
        };
        let tracks = embedded_subtitles_from_info(&info);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].ordinal, 0);
        assert!(tracks[0].extractable);
        assert!(tracks[0].display_label().contains("tur"));
        assert!(tracks[0].display_label().contains("Türkçe"));
        assert_eq!(tracks[1].ordinal, 1);
        assert!(!tracks[1].extractable);
        assert!(tracks[1].display_label().contains("English PGS"));
    }
}
