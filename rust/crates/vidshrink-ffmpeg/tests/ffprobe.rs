use serde_json::Value;
use vidshrink_core::MediaInfo;
use vidshrink_ffmpeg::ffprobe::probe_with;
use vidshrink_ffmpeg::tools::Captured;

fn cevapla(girdi: &Value, args: &[String]) -> Captured {
    let var = |ad: &str| args.iter().any(|a| a == ad);
    let alan = if var("-show_format") {
        "ana"
    } else if var("-show_frames") {
        "kare"
    } else if var("-read_intervals") {
        "kapak"
    } else {
        "altyazi"
    };
    let cevap = girdi[alan].as_str();
    Captured {
        code: if cevap.is_some() { 0 } else { 3 },
        stdout: cevap.unwrap_or_default().into(),
        stderr: b"  sahte hata  \n".to_vec(),
    }
}

#[test]
fn yoklama_csharp_ile_ayni() {
    let (mut toplam, mut hatali, mut farkli) = (0, 0, Vec::new());
    for satir in include_str!("veri/yoklama.jsonl").lines() {
        let v: Value = serde_json::from_str(satir).unwrap();
        let sonuc = probe_with(
            "girdi",
            v["boyut"].as_i64().unwrap(),
            v["ses"].as_bool().unwrap(),
            &|args| Ok(cevapla(&v["girdi"], args)),
        );
        match (sonuc, v["hata"].as_str()) {
            (Ok(bizim), None) => {
                let onun: MediaInfo = serde_json::from_value(v["beklenen"].clone()).unwrap();
                if bizim != onun {
                    farkli.push(format!("{toplam}\n  rust {bizim:?}\n  c#   {onun:?}"));
                }
            }
            (Err(bizim), Some(onun)) => {
                hatali += 1;
                if bizim.to_string() != onun {
                    farkli.push(format!("{toplam}\n  rust {bizim}\n  c#   {onun}"));
                }
            }
            (bizim, onun) => farkli.push(format!("{toplam}\n  rust {bizim:?}\n  c#   {onun:?}")),
        }
        toplam += 1;
    }
    assert!(
        farkli.is_empty(),
        "{} fark\n{}",
        farkli.len(),
        farkli[..farkli.len().min(4)].join("\n")
    );
    assert_eq!(toplam, 400);
    assert!(hatali > 20 && hatali < 200, "{hatali}");
}
