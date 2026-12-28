#[path = "../../vidshrink-core/tests/ortak/notlar.rs"]
mod notlar;
#[path = "../../vidshrink-core/tests/ortak/mod.rs"]
mod ortak;

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::path::Path;
use std::time::Instant;

use notlar::notlar;
use ortak::{Yetenek, farklari_yaz};
use serde_json::{Value, json};
use vidshrink_core::MediaInfo;
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::complexity::ComplexityProfile;
use vidshrink_core::engine::options::{FillPolicy, PlanOptions};
use vidshrink_core::engine::plan::EncodePlan;
use vidshrink_core::engine::retry::TrimSide;
use vidshrink_ffmpeg::attempts::{
    AskBeforeRetry, EncodeBackend, EncodeError, EncodeJob, EncodeStage, OvershootChoice,
    RetryPrompt, run_attempts,
};

struct Sahte<'a> {
    cagrilar: &'a [Value],
    gelen: Vec<Value>,
}

impl EncodeBackend for Sahte<'_> {
    fn encode(
        &mut self,
        plan: &EncodePlan,
        output: &Path,
        stage: EncodeStage,
        _: Instant,
    ) -> Result<Vec<String>, EncodeError> {
        let gecis = if stage.pass_count == 1 { 0 } else { stage.pass };
        let bayt = self
            .cagrilar
            .get(self.gelen.len())
            .map_or(1, |c| c["bayt"].as_i64().unwrap());
        self.gelen
            .push(json!({ "gecis": gecis, "plan": plan_izi(plan), "bayt": bayt }));
        if bayt < 0 {
            return Err(EncodeError::Ffmpeg {
                code: 1,
                tail: "sahte".into(),
            });
        }
        if gecis != 1 {
            File::create(output)?.set_len(bayt.unsigned_abs())?;
        }
        Ok(Vec::new())
    }
}

fn plan_izi(p: &EncodePlan) -> Value {
    json!({
        "codec": p.codec,
        "mode": p.mode,
        "videoBitrateK": p.video_bitrate_k,
        "crf": p.crf,
        "width": p.width,
        "height": p.height,
        "fps": p.fps,
        "audioBitrateK": p.audio_bitrate_k,
        "nonVideoK": p.non_video_k(),
        "bitrateBias": p.bitrate_bias,
        "peakEqualsRate": p.peak_equals_rate,
    })
}

fn boy(yol: &Path) -> i64 {
    fs::metadata(yol).map_or(-1, |m| i64::try_from(m.len()).unwrap())
}

fn kos(v: &Value, info: &MediaInfo, plan: EncodePlan, klasor: &Path) -> Value {
    let cikti = klasor.join("cikti.mp4");
    let _ = fs::remove_file(&cikti);
    let mut sahte = Sahte {
        cagrilar: v["cagrilar"].as_array().unwrap(),
        gelen: Vec::new(),
    };
    let job = EncodeJob {
        scene_seconds: None,
        info,
        output: &cikti,
        target_mb: v["hedef"].as_f64().unwrap(),
        fill_policy: match v["politika"].as_str().unwrap() {
            "FillTarget" => FillPolicy::FillTarget,
            _ => FillPolicy::QualityCeiling,
        },
    };
    let secimler = v["sorular"].as_array();
    let mut sorulan = Vec::new();
    let mut sor = |s: &RetryPrompt| {
        let secim = secimler
            .and_then(|l| l.get(sorulan.len()))
            .map_or("Leave", |l| l["secim"].as_str().unwrap());
        sorulan.push(json!({
            "attempt": s.attempt,
            "maxAttempts": s.max_attempts,
            "targetMb": s.target_mb,
            "actualMb": s.actual_mb,
            "hasUnderBandFallback": s.fallback_mb.is_some(),
            "fallbackMb": s.fallback_mb.unwrap_or(0.0),
            "secim": secim,
        }));
        match secim {
            "Retry" => OvershootChoice::Retry,
            "AcceptLarger" => OvershootChoice::AcceptLarger,
            "TrimEnd" => OvershootChoice::Trim(TrimSide::End),
            _ => OvershootChoice::Leave,
        }
    };
    let ask: Option<AskBeforeRetry> = secimler.is_some().then_some(&mut sor);
    let sonuc = match run_attempts(&job, plan, &mut sahte, ask) {
        Err(_) => json!({ "hata": true, "dosya": boy(&cikti) }),
        Ok(s) => {
            let iz: Vec<_> = s
                .trace
                .iter()
                .map(|t| {
                    json!({
                        "number": t.number,
                        "branch": t.branch,
                        "aimMb": t.aim_mb,
                        "actualMb": t.actual_mb,
                        "videoBitrateK": t.video_bitrate_k,
                        "mode": t.mode,
                        "measuredEfficiency": t.measured_efficiency,
                    })
                })
                .collect();
            json!({
                "success": s.success,
                "outputMb": s.output_mb,
                "attempts": s.attempts,
                "teslim": s.delivered_attempt,
                "error": s.error,
                "underBand": s.under_band,
                "ceilingExceeded": s.ceiling_exceeded,
                "overTarget": s.over_target,
                "saturated": s.saturated,
                "plan": plan_izi(&s.plan_used),
                "notlar": notlar(&s.plan_used),
                "iz": iz,
                "dosya": boy(&cikti),
            })
        }
    };
    let artik = fs::read_dir(klasor)
        .unwrap()
        .filter(|d| d.as_ref().unwrap().path() != cikti)
        .count();
    json!({
        "cagrilar": sahte.gelen,
        "sorular": secimler.map(|_| sorulan),
        "sonuc": sonuc,
        "artik": artik,
    })
}

#[test]
fn deneme_dongusu_csharp_ile_birebir() {
    let mut kaynaklar: HashMap<String, MediaInfo> = HashMap::new();
    let mut secenekler: HashMap<String, PlanOptions> = HashMap::new();
    let mut profiller: HashMap<String, ComplexityProfile> = HashMap::new();
    let mut yetenekler: HashMap<String, Yetenek> = HashMap::new();
    let klasor = std::env::temp_dir().join(format!("vidshrink-kosu-{}", std::process::id()));
    fs::create_dir_all(&klasor).unwrap();
    let mut alanlar: BTreeMap<String, usize> = BTreeMap::new();
    let mut ornekler = Vec::new();
    let (mut olculen, mut farkli) = (0, 0);
    for satir in include_str!("veri/kosu.jsonl").lines() {
        let v: Value = serde_json::from_str(satir).unwrap();
        let ad = |alan: &str| v[alan].as_str().unwrap_or_default().to_owned();
        let al = |alan: &str| v[alan].clone();
        match ad("tur").as_str() {
            "kaynak" => {
                kaynaklar.insert(ad("ad"), serde_json::from_value(al("bilgi")).unwrap());
            }
            "secenek" => {
                secenekler.insert(ad("ad"), serde_json::from_value(al("secenek")).unwrap());
            }
            "profil" => {
                profiller.insert(ad("ad"), serde_json::from_value(al("profil")).unwrap());
            }
            "yetenek" => {
                let yetenek = Yetenek {
                    kodekler: serde_json::from_value(al("kodekler")).unwrap(),
                    secenekler: v["secenekler"].as_bool().unwrap(),
                    hdr10: v["hdr10"].as_str().map(str::to_owned),
                };
                yetenekler.insert(ad("ad"), yetenek);
            }
            _ => {
                olculen += 1;
                let info = &kaynaklar[&ad("kaynak")];
                let options = secenekler[&ad("secenek")].with_target(v["hedef"].as_f64().unwrap());
                let profil = v["profil"].as_str().map(|p| &profiller[p]);
                let yetenek = &yetenekler[&ad("yetenek")];
                let plan = calculator::build(info, &options, profil, Some(yetenek))
                    .unwrap()
                    .plan;
                let gelen = kos(&v, info, plan, &klasor);
                let beklenen = json!({
                    "cagrilar": v["cagrilar"], "sorular": v["sorular"], "sonuc": v["sonuc"], "artik": 0,
                });
                let mut fark = Vec::new();
                farklari_yaz("", &gelen, &beklenen, &mut fark);
                if !fark.is_empty() {
                    farkli += 1;
                    if ornekler.len() < 4 {
                        let metin: Vec<_> = fark.iter().map(|f| f.1.as_str()).collect();
                        ornekler.push(format!("tohum {}\n{}", v["tohum"], metin.join("\n")));
                    }
                    for (alan, _) in fark {
                        *alanlar.entry(alan).or_default() += 1;
                    }
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&klasor);
    assert_eq!(olculen, 699);
    assert_eq!(
        farkli,
        0,
        "{farkli} / {olculen} koşu farklı, alanlar {alanlar:?}\n{}",
        ornekler.join("\n")
    );
}
