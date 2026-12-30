use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use vidshrink_subtitles::{
    MemorySessionStore, Method, NetworkError, OpenSubtitles, Request, Response, Session,
    SessionStore, SubtitleCandidate, SubtitleQuery, Transport, mask, token_expiry,
};

const SIMDI: i64 = 1_800_000_000;

fn satirlar(ad: &str, tur: &str, sayi: usize) -> Vec<Value> {
    let yol = format!(
        "{}/../vidshrink-core/tests/veri/{ad}.jsonl",
        env!("CARGO_MANIFEST_DIR")
    );
    let satirlar: Vec<Value> = fs::read_to_string(yol)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect();
    assert_eq!(satirlar.len(), sayi, "{tur}");
    satirlar
}

fn cozul(v: &Value) -> String {
    let bayt = v
        .as_str()
        .unwrap()
        .as_bytes()
        .chunks(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
        .collect();
    String::from_utf8(bayt).unwrap()
}

#[derive(Clone, Default)]
struct Ag {
    yanitlar: Arc<Mutex<VecDeque<Value>>>,
    istekler: Arc<Mutex<Vec<Value>>>,
}

impl Transport for Ag {
    fn send(&self, istek: Request) -> Result<Response, NetworkError> {
        let baslik = |ad: &str| {
            istek
                .headers
                .iter()
                .find(|(b, _)| *b == ad)
                .map(|(_, d)| d.clone())
        };
        assert_eq!(baslik("User-Agent").as_deref(), Some("VidShrink v1.2.3"));
        self.istekler.lock().unwrap().push(json!({
            "yontem": if istek.method == Method::Get { "GET" } else { "POST" },
            "adres": istek.url,
            "anahtar": baslik("Api-Key"),
            "kabul": baslik("Accept"),
            "kimlik": baslik("Authorization"),
            "govde": istek.json.as_deref().map(govde),
        }));
        let yanit = self.yanitlar.lock().unwrap().pop_front().unwrap();
        match yanit["durum"].as_u64().unwrap() {
            0 => Err(NetworkError("kopuk".to_owned())),
            durum => Ok(Response {
                status: durum as u16,
                retry_after: yanit["bekle"].as_str().map(str::to_owned),
                body: yanit["govde"].as_str().unwrap().as_bytes().to_vec(),
            }),
        }
    }
}

#[derive(Clone, Default)]
struct Depo(Arc<MemorySessionStore>);

impl SessionStore for Depo {
    fn read(&self) -> Option<Session> {
        self.0.read()
    }
    fn write(&self, oturum: &Session) {
        self.0.write(oturum);
    }
    fn clear(&self) {
        self.0.clear();
    }
}

fn govde(metin: &str) -> Value {
    serde_json::from_str(metin).unwrap()
}

fn karsilastir(tur: &str, sayi: usize, islem: impl Fn(&OpenSubtitles, &Value) -> Value) {
    for v in satirlar("altyaziag", tur, sayi) {
        let ag = Ag::default();
        ag.yanitlar
            .lock()
            .unwrap()
            .extend(v["yanitlar"].as_array().unwrap().iter().cloned());
        let depo = Depo::default();
        if let Some(oturum) = v["oturum"].as_object() {
            depo.write(&Session {
                token: oturum["bilet"].as_str().unwrap().to_owned(),
                host: oturum["konak"].as_str().unwrap().to_owned(),
                expires: oturum["biter"].as_i64().unwrap(),
            });
        }
        let mut saglayici = OpenSubtitles::new(
            Box::new(ag.clone()),
            Box::new(depo.clone()),
            v["anahtar"].as_str().unwrap_or_default(),
            "1.2.3",
        )
        .with_clock(|| SIMDI);
        if let Some(taban) = v["taban"].as_str() {
            saglayici = saglayici.with_base(taban);
        }
        let sonuc = islem(&saglayici, &v["girdi"]);
        let sonra = depo
            .read()
            .map(|o| json!({"bilet": o.token, "konak": o.host, "biter": o.expires}));
        let mut istekler = v["istekler"].clone();
        for istek in istekler.as_array_mut().unwrap() {
            if let Some(metin) = istek["govde"].as_str() {
                istek["govde"] = govde(metin);
            }
        }
        assert_eq!(json!(*ag.istekler.lock().unwrap()), istekler, "{v}");
        assert_eq!(
            json!([sonuc, sonra]),
            json!([v["sonuc"], v["sonra"]]),
            "{v}"
        );
    }
}

#[test]
fn oturum_acma_csharp_ile_ayni() {
    karsilastir("giris", 20, |p, g| {
        let s = p.login(
            g["ad"].as_str().unwrap(),
            g["parola"].as_str().unwrap(),
            &AtomicBool::new(false),
        );
        json!({"kol": format!("{:?}", s.outcome), "ayrinti": s.detail})
    });
}

#[test]
fn arama_csharp_ile_ayni() {
    karsilastir("ara", 22, |p, g| {
        let sorgu = SubtitleQuery {
            movie_hash: g["ozet"].as_str().map(str::to_owned),
            name: g["ad"].as_str().unwrap_or_default().to_owned(),
            languages: g["diller"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d.as_str().unwrap().to_owned())
                .collect(),
        };
        let s = p.search(&sorgu, &AtomicBool::new(false));
        let adaylar: Vec<Value> = s
            .candidates
            .iter()
            .map(|a| {
                json!([
                    a.file_id,
                    a.language,
                    a.release,
                    a.file_name,
                    a.download_count,
                    a.hash_match
                ])
            })
            .collect();
        json!({"kol": format!("{:?}", s.outcome), "adaylar": adaylar})
    });
}

fn aday(dil: &str) -> SubtitleCandidate {
    SubtitleCandidate {
        file_id: 77,
        language: dil.to_owned(),
        release: String::new(),
        file_name: String::new(),
        download_count: 0,
        hash_match: false,
    }
}

struct Klasor(std::path::PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let yol =
            std::env::temp_dir().join(format!("vidshrink-altyazi-{ad}-{}", std::process::id()));
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn indirme_csharp_ile_ayni() {
    let klasor = Klasor::yeni("indir");
    karsilastir("indir", 31, |p, g| {
        let s = p.download(
            &aday(g["dil"].as_str().unwrap()),
            &klasor.0.join("Film.2020.mkv"),
            &AtomicBool::new(false),
        );
        let icerik = s.path.as_deref().map(|yol| {
            let icerik = fs::read_to_string(yol).unwrap();
            fs::remove_file(yol).unwrap();
            icerik
        });
        json!({
            "kol": format!("{:?}", s.outcome),
            "kalan": s.remaining.unwrap_or(-1),
            "bekle": s.retry_after_seconds,
            "dosya": s.path.as_deref().and_then(Path::file_name).map(|n| n.to_str().unwrap()),
            "icerik": icerik,
        })
    });
}

#[test]
fn bilet_omru_csharp_ile_ayni() {
    for v in satirlar("altyazikodlama", "omur", 20) {
        assert_eq!(json!(token_expiry(&cozul(&v["girdi"]))), v["biter"], "{v}");
    }
}

#[test]
fn maskeleme_csharp_ile_ayni() {
    for v in satirlar("altyazikodlama", "maske", 15) {
        let sirlar: Vec<&str> = v["sirlar"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap_or_default())
            .collect();
        assert_eq!(
            mask(&cozul(&v["girdi"]), &sirlar),
            cozul(&v["sonuc"]),
            "{v}"
        );
    }
}

#[test]
fn var_olan_altyazinin_ustune_yazmaz_ve_klasorden_cikmaz() {
    let klasor = Klasor::yeni("ad");
    let film = klasor.0.join("Film.mkv");
    let indir = |dil: &str, iptal: bool| {
        let ag = Ag::default();
        ag.yanitlar.lock().unwrap().extend([
            json!({"durum": 200, "govde": "{\"link\":\"https://x.test/a\"}"}),
            json!({"durum": 200, "govde": "yeni"}),
        ]);
        OpenSubtitles::new(
            Box::new(ag.clone()),
            Box::new(Depo::default()),
            "K",
            "1.2.3",
        )
        .download(&aday(dil), &film, &AtomicBool::new(iptal))
        .path
    };
    fs::write(klasor.0.join("Film.tr.srt"), "eski").unwrap();
    assert_eq!(indir("tr", false), Some(klasor.0.join("Film.tr.2.srt")));
    assert_eq!(indir("tr", false), Some(klasor.0.join("Film.tr.3.srt")));
    assert_eq!(
        fs::read_to_string(klasor.0.join("Film.tr.srt")).unwrap(),
        "eski"
    );
    assert_eq!(indir("../../x", false), Some(klasor.0.join("Film.x.srt")));
    assert_eq!(indir("de", true), None);
}
