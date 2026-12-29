use std::fs;

use serde_json::{Value, json};
use vidshrink_core::engine::codec::HostPlatform;
use vidshrink_core::json::Json;
use vidshrink_core::sayi::genel;
use vidshrink_core::update::{
    BadgeState, Health, ManifestError, ManifestFile, Moment, Settings, architecture, is_newer,
    manifest, names, settings,
};

const AN: &str = "2026-12-29T08:09:10.0001234+03:00";

fn karsilastir(tur: &str, sayi: usize, islem: impl Fn(&Value) -> (Value, Value)) {
    let yol = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/veri/guncelleme.jsonl");
    let satirlar: Vec<Value> = fs::read_to_string(yol)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect();
    assert_eq!(satirlar.len(), sayi);
    let farklar: Vec<String> = satirlar
        .iter()
        .filter_map(|v| {
            let (bulunan, beklenen) = islem(v);
            (bulunan != beklenen).then(|| format!("{v}\n  rust {bulunan}\n  c#   {beklenen}"))
        })
        .collect();
    assert!(
        farklar.is_empty(),
        "{} fark\n{}",
        farklar.len(),
        farklar[..farklar.len().min(3)].join("\n")
    );
}

fn yazi(v: &Value) -> &str {
    v.as_str().unwrap()
}

#[test]
fn surum_karsilastirmasi_ayni() {
    karsilastir("surum", 444, |v| {
        let (a, b) = (yazi(&v["aday"]), yazi(&v["eski"]));
        (
            json!([is_newer(a, b), is_newer(b, a)]),
            json!([v["yeni"], v["ters"]]),
        )
    });
}

#[test]
fn mimari_karari_ayni() {
    karsilastir("mimari", 264, |v| {
        let g = &v["girdi"];
        let k = architecture::decide(
            &[g[0].as_str(), g[1].as_str(), g[2].as_str()],
            g[3].as_bool().unwrap(),
        );
        (
            json!([
                k.architecture,
                k.assumed_note.is_some(),
                k.assumed_note.unwrap_or_default()
            ]),
            v["sonuc"].clone(),
        )
    });
}

#[test]
fn paket_adlari_ayni() {
    karsilastir("adlar", 9, |v| {
        let platform = match yazi(&v["platform"]) {
            "windows" => HostPlatform::Windows,
            "macos" => HostPlatform::MacOs,
            _ => HostPlatform::Linux,
        };
        let rid = names::rid(platform, yazi(&v["mimari"]));
        let adlar = [
            names::manifest(&rid),
            names::app_archive(&rid),
            names::launcher_archive(&rid),
            names::package(&rid),
            names::checksums(&rid),
        ];
        (
            json!([
                rid,
                names::RELEASED_RIDS.contains(&rid.as_str()),
                adlar,
                names::latest_asset_url(&adlar[0])
            ]),
            json!([v["rid"], v["yayinda"], v["adlar"], v["adres"]]),
        )
    });
}

#[test]
fn manifest_okumasi_ayni() {
    let dosyalar = |d: &[ManifestFile]| -> Vec<Value> {
        d.iter()
            .map(|f| json!([f.path, f.sha256, f.size]))
            .collect()
    };
    karsilastir("manifest", 513, |v| {
        let bulunan = match manifest::parse(yazi(&v["metin"])) {
            Ok(m) => json!({
                "version": m.version,
                "commit": m.commit,
                "rid": m.rid,
                "built": m.built.map(|b| b.to_string()),
                "files": dosyalar(&m.files),
                "launcher": dosyalar(&m.launcher),
                "shell": dosyalar(&m.shell),
            }),
            Err(_) => json!({ "hata": true }),
        };
        (bulunan, v["sonuc"].clone())
    });
}

#[test]
fn klasor_disina_cikan_yol_reddedilir() {
    for yol in [
        "../a", "a/../b", "/etc/a", "C:/a", "C:a", "a//b", "a/", "./a", "..\\\\a",
    ] {
        let metin = format!(
            "{{\"version\":\"1\",\"files\":[{{\"path\":\"{yol}\",\"sha256\":\"a\",\"size\":1}}]}}"
        );
        assert!(
            matches!(manifest::parse(&metin), Err(ManifestError::UnsafePath(_))),
            "{yol}"
        );
    }
}

fn ayar_yaz(s: &Settings) -> Value {
    json!([
        s.auto_update,
        s.fast_gpu,
        s.language,
        genel(s.target_mb),
        genel(s.quality_target),
        s.intent,
        s.chip_size_capped,
        s.codec,
        s.may_lower_resolution,
        s.fixed_resolution,
        s.whatsapp_compatible,
        s.may_lower_fps,
        s.fill_policy,
        s.hdr_policy,
        s.quality_mode,
        s.quality_value,
        s.container,
        s.convert_codec,
        s.convert_codec_name,
        s.resolution,
        s.custom_resolution,
        s.convert_fps,
        s.custom_fps,
        s.convert_audio,
        s.audio_bitrate,
        s.trim_start,
        s.trim_end,
        s.share_target,
        s.share_retention
    ])
}

#[test]
fn ayar_dosyasi_ayni_okunur_ve_yazilir() {
    karsilastir("ayar", 713, |v| {
        let metin = yazi(&v["metin"]);
        let ayar = Settings::read(metin, HostPlatform::Windows);
        if v["sonuc"]["atar"] == true {
            return (Value::Null, Value::Null);
        }
        let mut beklenen = v["sonuc"].clone();
        for i in [3, 4] {
            beklenen["ayar"][i] = json!(genel(beklenen["ayar"][i].as_f64().unwrap()));
        }
        (
            json!({ "ayar": ayar_yaz(&ayar), "yazi": ayar.merge_into(metin) }),
            beklenen,
        )
    });
}

#[test]
fn yanlis_turdeki_alan_oburlerini_dusurmez() {
    let ayar = Settings::read(
        "{\"intent\":\"x\",\"codec\":4,\"language\":\"tr\"}",
        HostPlatform::Windows,
    );
    assert_eq!((ayar.intent, ayar.codec), (1, 4));
    assert_eq!(ayar.language.as_deref(), Some("tr"));
}

#[test]
fn varsayilan_acik_gocu_ayni() {
    karsilastir("goc", 4, |v| {
        let kok = Json::parse(yazi(&v["metin"])).unwrap();
        let bulunan = [
            HostPlatform::Windows,
            HostPlatform::MacOs,
            HostPlatform::Linux,
        ]
        .map(|p| settings::migrates_off(&kok, p));
        (json!(bulunan), v["sonuc"].clone())
    });
    let kapali = |p| Settings::read("{\"autoUpdate\":false}", p).auto_update;
    assert!(kapali(HostPlatform::MacOs));
    assert!(!kapali(HostPlatform::Linux));
    assert!(!Settings::defaults(HostPlatform::Linux).auto_update);
}

fn saglik_yaz(h: &Health) -> Value {
    json!([
        h.last_success.map(|m| m.to_string()),
        h.failing_since.map(|m| m.to_string()),
        h.failures,
        h.last_error,
        h.is_stuck()
    ])
}

#[test]
fn guncelleme_sagligi_ayni() {
    let an = Moment::parse(AN).unwrap();
    karsilastir("saglik", 300, |v| {
        let okunan = Health::read(yazi(&v["metin"]));
        let dusus = Health::read(&okunan.clone().failed(an, "takas düştü").to_json());
        let basari = Health::read(&Health::succeeded(an).to_json());
        (
            json!([saglik_yaz(&okunan), saglik_yaz(&dusus), saglik_yaz(&basari)]),
            json!([v["okunan"], v["dusus"], v["basari"]]),
        )
    });
}

#[test]
fn rozet_metni_ayni() {
    let an = Moment::parse(AN).unwrap();
    let durumlar = [
        BadgeState::Checking,
        BadgeState::UpToDate,
        BadgeState::NewVersion,
        BadgeState::Offline,
        BadgeState::Installing,
        BadgeState::Downloading,
        BadgeState::Ready,
    ];
    karsilastir("rozet", 7, |v| {
        let durum = durumlar
            .into_iter()
            .find(|d| format!("{d:?}") == yazi(&v["durum"]))
            .unwrap();
        (json!(durum.compose("Güncel", an)), v["sonuc"].clone())
    });
}

#[test]
fn an_okunup_yazilinca_degismez() {
    for metin in [
        "0001-01-01T00:00:00.0000000+00:00",
        "1970-01-01T00:00:00.0000000+00:00",
        "2000-02-29T23:59:59.9999999-14:00",
        "2026-12-31T23:59:59.0000001+14:00",
        "9999-12-31T23:59:59.9999999+00:00",
    ] {
        assert_eq!(Moment::parse(metin).unwrap().to_string(), metin);
    }
    assert_eq!(
        Moment::parse("1970-01-01T00:00:00Z").unwrap().utc_ticks(),
        vidshrink_core::update::moment::UNIX_EPOCH_TICKS
    );
}
