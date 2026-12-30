use std::path::Path;

use serde_json::{Value, json};
use vidshrink_core::image_sequence::SequenceFrame;
use vidshrink_core::locale::culture;
use vidshrink_core::manual_crop::{ContentArea, CropFraction};
use vidshrink_core::media::ImageSequence;
use vidshrink_core::reservations::OutputReservations;
use vidshrink_core::titles::{self, SourceTitle, TitleRequest};
use vidshrink_core::{MediaInfo, loudness, media_report};

fn karsilastir(tur: &str, sayi: usize, islem: impl Fn(&Value) -> (Value, Value)) {
    let satirlar: Vec<Value> = include_str!("veri/kaynak.jsonl")
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect();
    assert_eq!(satirlar.len(), sayi);
    let farkli: Vec<String> = satirlar
        .iter()
        .filter_map(|v| {
            let (bizim, onun) = islem(v);
            (bizim != onun).then(|| format!("{v}\n  rust {bizim}\n  c#   {onun}"))
        })
        .collect();
    assert!(
        farkli.is_empty(),
        "{} fark\n{}",
        farkli.len(),
        farkli[..farkli.len().min(4)].join("\n")
    );
}

fn oku<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap()
}

fn sayilar(v: &Value) -> Vec<f64> {
    oku(v)
}

#[test]
fn resim_dizisi_csharp_ile_ayni() {
    karsilastir("dizi", 88, |v| {
        let bizim = ImageSequence::detect(&oku::<Vec<String>>(&v["dosyalar"]));
        let onun: Option<ImageSequence> = oku(&v["sonuc"]);
        (
            json!([bizim, bizim.as_ref().map(ImageSequence::display_name)]),
            json!([onun, v["ad"]]),
        )
    });
}

#[test]
fn resim_dizisi_bilgisi_csharp_ile_ayni() {
    karsilastir("dizibilgi", 3, |v| {
        let klasor = "D:/dizi";
        let dosyalar: Vec<String> = (1..=v["adet"].as_i64().unwrap())
            .map(|n| format!("{klasor}/kare_{n:03}.png"))
            .collect();
        let kare = &v["kare"];
        let kare = SequenceFrame {
            width: oku(&kare["width"]),
            height: oku(&kare["height"]),
            codec: oku(&kare["codec"]),
            pixel_format: oku(&kare["pixelFormat"]),
        };
        let mut bizim = ImageSequence::detect(&dosyalar).unwrap().to_media_info(
            &kare,
            oku(&v["fps"]),
            oku(&v["boyut"]),
        );
        let ad = Path::new(&std::mem::take(&mut bizim.file_path))
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(bizim.sequence.take().unwrap().files, dosyalar);
        (
            json!([ad, bizim]),
            json!([v["ad"], oku::<MediaInfo>(&v["sonuc"])]),
        )
    });
}

#[test]
fn elle_kirpma_csharp_ile_ayni() {
    karsilastir("kirp", 160, |v| {
        let f: CropFraction = oku(&v["f"]);
        let tasinan: Option<CropFraction> = oku(&v["tasinan"]);
        let bizim = tasinan.map(|_| f.moved(oku(&v["dx"]), oku(&v["dy"])));
        (
            json!([f.to_source(oku(&v["gen"]), oku(&v["yuk"])), bizim]),
            json!([v["sonuc"], tasinan]),
        )
    });
    karsilastir("ekran", 30, |v| {
        let (n, a) = (sayilar(&v["n"]), sayilar(&v["alan"]));
        let alan = ContentArea {
            x: a[0],
            y: a[1],
            width: a[2],
            height: a[3],
        };
        (
            json!(CropFraction::from_screen((n[0], n[1]), (n[2], n[3]), &alan)),
            json!(oku::<CropFraction>(&v["sonuc"])),
        )
    });
}

#[test]
fn baslik_secimi_csharp_ile_ayni() {
    karsilastir("baslik", 120, |v| {
        let basliklar: Vec<SourceTitle> = oku(&v["basliklar"]);
        let istek = TitleRequest {
            number: oku(&v["numara"]),
            main_feature: oku(&v["ana"]),
            min_seconds: oku(&v["asgari"]),
            max_seconds: oku(&v["azami"]),
        };
        let bizim = match titles::choose(&basliklar, &istek) {
            Ok(secilen) => {
                json!([null, secilen, titles::apply(oku(&v["bilgi"]), secilen)])
            }
            Err(hata) => json!([hata.to_string(), null, null]),
        };
        (
            bizim,
            json!([
                v["hata"],
                oku::<Option<SourceTitle>>(&v["secilen"]),
                oku::<Option<MediaInfo>>(&v["sonuc"])
            ]),
        )
    });
}

#[test]
fn ses_yuksekligi_csharp_ile_ayni() {
    karsilastir("ses", 16, |v| {
        let bizim = loudness::parse(v["metin"].as_str().unwrap()).map(
            |r| json!({"integratedLufs": r.integrated_lufs, "truePeakDbfs": r.true_peak_dbfs}),
        );
        let onun = v["sonuc"].as_object().map(|o| {
            json!({
                "integratedLufs": o["integratedLufs"].as_f64(),
                "truePeakDbfs": o["truePeakDbfs"].as_f64()
            })
        });
        (json!(bizim), json!(onun))
    });
    karsilastir("sesarg", 1, |v| {
        (json!(loudness::arguments("a b.mkv")), v["sonuc"].clone())
    });
}

#[test]
fn dosya_bilgisi_raporu_csharp_ile_ayni() {
    karsilastir("rapor", 73, |v| {
        let bolumler = media_report::build(&oku(&v["bilgi"]), culture(v["dil"].as_str().unwrap()));
        let metin = media_report::text(&bolumler, &|b| format!("[{} {}]", b.key, b.number), &|a| {
            format!("<{a}>")
        });
        let bolumler: Vec<Value> = bolumler
            .iter()
            .map(|b| {
                let alanlar: Vec<Value> = b
                    .fields
                    .iter()
                    .map(|a| json!({"key": a.key, "value": a.value, "valueIsKey": a.value_is_key}))
                    .collect();
                json!({"key": b.key, "number": b.number, "fields": alanlar})
            })
            .collect();
        (json!([bolumler, metin]), json!([v["bolumler"], v["metin"]]))
    });
}

#[test]
fn ayrilan_cikti_adi_ikinci_ise_verilmez() {
    let ayirma = OutputReservations::default();
    let sec = |dolu: &dyn Fn(&str) -> bool| {
        ["C:/a.mp4", "c:/A (2).mp4", "C:/a (3).mp4"]
            .into_iter()
            .find(|ad| !dolu(ad))
            .unwrap()
            .to_owned()
    };
    let ilk = ayirma.reserve(sec);
    let ikinci = ayirma.reserve(sec);
    assert_eq!((ilk.path(), ikinci.path()), ("C:/a.mp4", "c:/A (2).mp4"));
    assert!(ayirma.is_held("c:/A.MP4"));
    drop(ilk);
    assert!(!ayirma.is_held("C:/a.mp4"));
    assert_eq!(ayirma.reserve(sec).path(), "C:/a.mp4");
}
