// teknesyum-ui template hareket/rust/yay.rs
// Closed-form damped harmonic spring solver — matches yay.ts and Yay.cs.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct YayAyarlari {
    pub tepki_ms: f64,
    pub sonum: f64,
    pub esik: f64,
}

impl YayAyarlari {
    pub const KONTROL: Self = Self {
        tepki_ms: 180.0,
        sonum: 1.0,
        esik: 0.001,
    };

    pub const HAREKET: Self = Self {
        tepki_ms: 280.0,
        sonum: 0.85,
        esik: 0.001,
    };

    pub const fn new(tepki_ms: f64, sonum: f64) -> Self {
        Self {
            tepki_ms,
            sonum,
            esik: 0.001,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Yay {
    ayar: YayAyarlari,
    deger: f64,
    hiz: f64,
    hedef: f64,
    indirgenmis_hareket: bool,
}

impl Yay {
    pub fn new(ayar: YayAyarlari, baslangic: f64) -> Self {
        Self {
            ayar,
            deger: baslangic,
            hiz: 0.0,
            hedef: baslangic,
            indirgenmis_hareket: false,
        }
    }

    pub fn with_reduced_motion(mut self, reduced: bool) -> Self {
        self.indirgenmis_hareket = reduced;
        self
    }

    pub fn deger(&self) -> f64 {
        self.deger
    }

    pub fn hiz(&self) -> f64 {
        self.hiz
    }

    pub fn hedef(&self) -> f64 {
        self.hedef
    }

    pub fn indirgenmis_hareket(&self) -> bool {
        self.indirgenmis_hareket
    }

    pub fn set_indirgenmis_hareket(&mut self, reduced: bool) {
        self.indirgenmis_hareket = reduced;
    }

    pub fn ayarla(&mut self, deger: f64) {
        self.deger = deger;
        self.hedef = deger;
        self.hiz = 0.0;
    }

    pub fn hedef_ver(&mut self, yeni_hedef: f64) {
        self.hedef = yeni_hedef;
        if self.indirgenmis_hareket || self.ayar.tepki_ms <= 0.0 {
            self.ayarla(yeni_hedef);
        }
    }

    pub fn oturdu_mu(&self) -> bool {
        let w = (2.0 * std::f64::consts::PI) / (self.ayar.tepki_ms.max(1.0) / 1000.0);
        (self.deger - self.hedef).abs() <= self.ayar.esik && self.hiz.abs() <= self.ayar.esik * w
    }

    pub fn ilerle(&mut self, dt_sn: f64) -> f64 {
        if self.indirgenmis_hareket || self.ayar.tepki_ms <= 0.0 {
            self.ayarla(self.hedef);
            return self.deger;
        }
        let dt = dt_sn.clamp(0.0, 0.064);
        let (x, v) = adim(self.deger, self.hiz, self.hedef, dt, self.ayar);
        self.deger = x;
        self.hiz = v;
        if self.oturdu_mu() {
            self.deger = self.hedef;
            self.hiz = 0.0;
        }
        self.deger
    }
}

pub fn adim(konum: f64, hiz: f64, hedef: f64, dt_sn: f64, ayar: YayAyarlari) -> (f64, f64) {
    if ayar.tepki_ms <= 0.0 {
        return (hedef, 0.0);
    }
    let t = dt_sn;
    let w = (2.0 * std::f64::consts::PI) / (ayar.tepki_ms / 1000.0);
    let z = ayar.sonum;
    let x0 = konum - hedef;
    let v0 = hiz;
    let (x, v) = if z < 1.0 {
        let wd = w * (1.0 - z * z).sqrt();
        let e = (-z * w * t).exp();
        let c = (wd * t).cos();
        let s = (wd * t).sin();
        let b = (v0 + z * w * x0) / wd;
        let x = e * (x0 * c + b * s);
        let v = e * (v0 * c - (x0 * wd + z * w * (v0 + z * w * x0) / wd) * s);
        (x, v)
    } else if (z - 1.0).abs() < f64::EPSILON {
        let e = (-w * t).exp();
        let b = v0 + w * x0;
        (e * (x0 + b * t), e * (v0 - w * b * t))
    } else {
        let q = (z * z - 1.0).sqrt();
        let r1 = -w * (z - q);
        let r2 = -w * (z + q);
        let c2 = (v0 - r1 * x0) / (r2 - r1);
        let c1 = x0 - c2;
        let e1 = (r1 * t).exp();
        let e2 = (r2 * t).exp();
        (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
    };
    (hedef + x, v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_rate_independent() {
        let (x1, v1) = adim(0.0, 0.0, 1.0, 0.300, YayAyarlari::HAREKET);
        let mut x2 = 0.0;
        let mut v2 = 0.0;
        for _ in 0..300 {
            let (nx, nv) = adim(x2, v2, 1.0, 0.001, YayAyarlari::HAREKET);
            x2 = nx;
            v2 = nv;
        }
        assert!((x1 - x2).abs() < 1e-9);
        assert!((v1 - v2).abs() < 1e-7);
    }

    #[test]
    fn reverse_mid_flight_keeps_velocity() {
        let mut yay = Yay::new(YayAyarlari::KONTROL, 0.0);
        yay.hedef_ver(1.0);
        for _ in 0..70 {
            yay.ilerle(0.001);
        }
        let prev_v = yay.hiz();
        yay.hedef_ver(0.0);
        let (_, next_v) = adim(yay.deger(), yay.hiz(), 0.0, 0.000_001, YayAyarlari::KONTROL);
        assert!((next_v - prev_v).abs() < 0.01 * prev_v.abs());
    }

    #[test]
    fn reduced_motion_snaps() {
        let mut yay = Yay::new(YayAyarlari::HAREKET, 0.0).with_reduced_motion(true);
        yay.hedef_ver(320.0);
        assert_eq!(yay.deger(), 320.0);
        assert!(yay.oturdu_mu());
    }

    #[test]
    fn control_spring_does_not_overshoot() {
        let mut yay = Yay::new(YayAyarlari::KONTROL, 0.0);
        yay.hedef_ver(1.0);
        let mut peak = 0.0_f64;
        for _ in 0..1000 {
            peak = peak.max(yay.ilerle(0.001));
        }
        assert!(peak <= 1.0 + 1e-9);
        assert!(yay.oturdu_mu());
    }
}
