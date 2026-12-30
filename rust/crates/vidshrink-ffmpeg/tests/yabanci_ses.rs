use std::cell::Cell;

use vidshrink_core::MediaInfo;
use vidshrink_core::media::{SourceStream, StreamKind};
use vidshrink_core::subtitles::foreign_audio::ForeignAudioOutcome;
use vidshrink_ffmpeg::ffprobe::{ProbeError, count_subtitle_packets, find_foreign_audio};
use vidshrink_ffmpeg::tools::{Captured, ToolError};

fn yanit(kod: i32, cikti: &str) -> Captured {
    Captured {
        code: kod,
        stdout: cikti.as_bytes().to_vec(),
        stderr: Vec::new(),
    }
}

fn film(zorunlu: bool) -> MediaInfo {
    let altyazi = |index, is_forced| SourceStream {
        language: Some("eng".to_owned()),
        is_forced,
        ..SourceStream::new(index, StreamKind::Subtitle, "subrip")
    };
    MediaInfo {
        file_path: "film.mkv".to_owned(),
        duration_seconds: 6000.0,
        streams: vec![altyazi(2, false), altyazi(3, zorunlu)],
        ..MediaInfo::default()
    }
}

#[test]
fn paketler_akisa_gore_sayilir_bozuk_satir_atlanir() {
    let sayim = count_subtitle_packets("film.mkv", &|args| {
        assert!(args.windows(2).any(|p| p == ["-select_streams", "s"]));
        assert_eq!(args.last().unwrap(), "film.mkv");
        Ok(yanit(0, "2,10\r\n3,5\r\n2,7\r\n2,N/A\r\n\r\nbozuk\r\n"))
    })
    .unwrap()
    .unwrap();
    assert_eq!((sayim.len(), sayim[&2], sayim[&3]), (2, 2, 1));
    assert!(
        count_subtitle_packets("x", &|_| Ok(yanit(1, "2,10")))
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        count_subtitle_packets("x", &|_| Err(ToolError::Canceled)),
        Err(ProbeError::Tool(ToolError::Canceled))
    ));
}

#[test]
fn isaretli_altyazi_varken_dosya_taranmaz() {
    let tarama = Cell::new(0);
    let kos = |zorunlu, kod| {
        let cikti = "2,1\n".repeat(900) + &"3,1\n".repeat(12);
        find_foreign_audio(&film(zorunlu), None, &|_| {
            tarama.set(tarama.get() + 1);
            Ok(yanit(kod, &cikti))
        })
        .unwrap()
    };
    let isaretli = kos(true, 0);
    assert_eq!(isaretli.outcome, ForeignAudioOutcome::Flagged);
    assert_eq!((isaretli.number, tarama.get()), (Some(2), 0));

    let seyrek = kos(false, 0);
    assert_eq!(seyrek.outcome, ForeignAudioOutcome::Sparse);
    assert_eq!((seyrek.number, seyrek.packets), (Some(2), 12));
    assert_eq!((seyrek.fullest_packets, tarama.get()), (900, 1));

    assert_eq!(kos(false, 1).outcome, ForeignAudioOutcome::NotMeasured);
}
