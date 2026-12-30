use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::{fs, io};

use serde_json::{Value, json};
use vidshrink_core::engine::watch::{
    FileStamp, StateFiles, WatchEnd, WatchFiles, WatchFolder, WatchHost, WatchOptions,
    WatchOutcome, WatchState, is_candidate, open_state,
};

const GUN: i64 = 639_341_856_000_000_000;
const BASLANGIC: i64 = GUN + 37_230_000_000;

fn karsilastir(tur: &str, sayi: usize, islem: impl Fn(&Value) -> (Value, Value)) {
    let yol = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/veri/izleme.jsonl");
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

fn yazi(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

fn durum(d: &WatchState) -> Value {
    let kayitlar: Vec<Value> = d
        .processed
        .iter()
        .map(|e| {
            json!([
                e.name,
                e.length,
                e.failed,
                e.retried,
                e.exit_code,
                e.output,
                e.error,
                e.processed_utc_ticks
            ])
        })
        .collect();
    json!({ "surum": d.version, "kayitlar": kayitlar })
}

#[test]
fn adaylar_ayni() {
    karsilastir("aday", 26, |v| {
        (
            json!(is_candidate(v["ad"].as_str().unwrap())),
            v["sonuc"].clone(),
        )
    });
}

struct Raf {
    yazilar: RefCell<BTreeMap<String, String>>,
    kapali: Vec<String>,
    tasinamaz: bool,
}

impl StateFiles for Raf {
    fn exists(&self, yol: &str) -> bool {
        self.yazilar.borrow().contains_key(yol)
    }

    fn read(&self, yol: &str) -> io::Result<String> {
        Ok(self.yazilar.borrow()[yol].clone())
    }

    fn can_write(&self, yol: &str) -> bool {
        !self.kapali.iter().any(|k| k == yol)
    }

    fn rename(&self, kaynak: &str, hedef: &str) -> io::Result<()> {
        if self.tasinamaz {
            return Err(io::Error::other("taşınamadı"));
        }
        let mut yazilar = self.yazilar.borrow_mut();
        let icerik = yazilar.remove(kaynak).unwrap();
        yazilar.insert(hedef.to_owned(), icerik);
        Ok(())
    }
}

#[test]
fn durum_dosyasi_ayni_yerden_okunur_bozugu_ayni_adla_saklanir() {
    let adaylar = ["/izle/d.json", "/cikti/d.json", "/yedek/d.json"].map(str::to_owned);
    karsilastir("durum", 600, |v| {
        let secili = |alan: &str| {
            let alan = v[alan].as_array().unwrap().clone();
            adaylar.iter().cloned().zip(alan)
        };
        let raf = Raf {
            yazilar: RefCell::new(
                secili("metinler")
                    .filter_map(|(a, m)| Some((a, yazi(&m)?)))
                    .collect(),
            ),
            kapali: secili("kapali")
                .filter(|(_, k)| *k == true)
                .map(|(a, _)| a)
                .collect(),
            tasinamaz: v["tasinamaz"] == true,
        };
        let yer = open_state(&raf, &adaylar, BASLANGIC).unwrap();
        (
            json!([
                yer.path,
                yer.writable,
                yer.corrupt_backup,
                durum(&yer.state),
                *raf.yazilar.borrow()
            ]),
            json!([
                v["secilen"],
                v["yazilir"],
                v["yedek"],
                v["durum"],
                v["kalan"]
            ]),
        )
    });
}

struct Sahne {
    dosyalar: RefCell<BTreeMap<String, (FileStamp, bool)>>,
    ciktilar: RefCell<Vec<String>>,
    silinen: RefCell<Vec<String>>,
    adimlar: RefCell<VecDeque<Value>>,
    simdi: Cell<i64>,
    iptal: Cell<bool>,
    yazilmaz: bool,
}

impl Sahne {
    fn uygula(&self, isler: &Value) {
        for i in isler.as_array().unwrap() {
            let yol = format!("/izle/{}", i["ad"].as_str().unwrap());
            let mut dosyalar = self.dosyalar.borrow_mut();
            if i["is"] == "sil" {
                dosyalar.remove(&yol);
            } else {
                let damga = FileStamp {
                    length: i["boy"].as_i64().unwrap(),
                    modified_utc_ticks: GUN + i["zaman"].as_i64().unwrap(),
                };
                dosyalar.insert(yol, (damga, i["kilitli"] == true));
            }
        }
    }
}

impl WatchFiles for Sahne {
    fn list(&self, _: &str) -> Vec<String> {
        self.dosyalar.borrow().keys().rev().cloned().collect()
    }

    fn stat(&self, yol: &str) -> Option<FileStamp> {
        self.dosyalar.borrow().get(yol).map(|d| d.0)
    }

    fn is_locked(&self, yol: &str) -> bool {
        self.dosyalar.borrow()[yol].1
    }
}

impl WatchHost for Sahne {
    fn now_utc_ticks(&self) -> i64 {
        self.simdi.get()
    }

    fn is_canceled(&self) -> bool {
        self.iptal.get()
    }

    fn wait(&self, _: i64) {
        let adim = self.adimlar.borrow_mut().pop_front();
        match adim {
            Some(adim) if !self.iptal.get() => {
                self.simdi.set(self.simdi.get() + adim[0].as_i64().unwrap());
                self.uygula(&adim[1]);
            }
            _ => self.iptal.set(true),
        }
    }

    fn save(&self, _: &str, _: &str) -> io::Result<()> {
        if self.yazilmaz {
            return Err(io::Error::other("yazılamadı"));
        }
        Ok(())
    }

    fn discard(&self, yol: &str) {
        let mut ciktilar = self.ciktilar.borrow_mut();
        if let Some(yer) = ciktilar.iter().position(|c| c == yol) {
            ciktilar.remove(yer);
            self.silinen.borrow_mut().push(yol.to_owned());
        }
    }
}

#[test]
fn izleme_ayni_olaylari_ayni_sirayla_yasar() {
    karsilastir("kosu", 700, |v| {
        let sahne = Sahne {
            dosyalar: RefCell::default(),
            ciktilar: RefCell::default(),
            silinen: RefCell::default(),
            adimlar: RefCell::new(v["adimlar"].as_array().unwrap().iter().cloned().collect()),
            simdi: Cell::new(BASLANGIC),
            iptal: Cell::new(false),
            yazilmaz: v["yazilmaz"] == true,
        };
        sahne.uygula(&v["ilk"]);
        let ilk = v["durum"]
            .as_str()
            .map_or_else(WatchState::default, |m| WatchState::parse(m).unwrap());
        let secenek = WatchOptions {
            folder: "/izle".into(),
            state_path: "/izle/d.json".into(),
            interval_ticks: 0,
            stable_ticks: v["oturma"].as_i64().unwrap(),
            once: v["birKez"] == true,
            ignore_case: true,
        };
        let mut izleyici = WatchFolder::new(secenek, ilk);
        let mut sonuclar = v["sonuclar"].as_array().unwrap().iter().cycle();
        let mut gunluk = Vec::new();
        let son = izleyici.run(
            &sahne,
            |_| {
                let s = sonuclar.next().unwrap();
                let cikti = yazi(&s["cikti"]);
                if let Some(c) = &cikti
                    && !sahne.ciktilar.borrow().contains(c)
                {
                    sahne.ciktilar.borrow_mut().push(c.clone());
                }
                sahne.uygula(&s["sirada"]);
                if s["iptal"] == true {
                    sahne.iptal.set(true);
                }
                WatchOutcome {
                    exit_code: s["kod"].as_i64().unwrap() as i32,
                    success: s["basarili"] == true,
                    output: cikti,
                    error: yazi(&s["hata"]),
                }
            },
            &mut |e| gunluk.push(json!([format!("{:?}", e.kind), e.path, e.detail])),
        );
        let sonuc = match son {
            WatchEnd::Finished => "Finished",
            WatchEnd::Canceled => "Cancelled",
        };
        (
            json!([
                gunluk,
                sonuc,
                izleyici.failed_count(),
                izleyici.collided_count(),
                durum(izleyici.state()),
                izleyici.state().serialize(),
                *sahne.silinen.borrow()
            ]),
            json!([
                v["gunluk"],
                v["sonuc"],
                v["basarisiz"],
                v["cakisan"],
                v["son"],
                v["yazi"],
                v["silinen"]
            ]),
        )
    });
}
