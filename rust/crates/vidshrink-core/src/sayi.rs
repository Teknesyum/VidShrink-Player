pub fn yuvarla(x: f64, basamak: u32) -> f64 {
    olcekli(x, basamak, f64::round_ties_even)
}

#[allow(clippy::disallowed_methods)]
pub fn yuvarla_uzak(x: f64, basamak: u32) -> f64 {
    olcekli(x, basamak, f64::round)
}

#[allow(clippy::disallowed_methods)]
pub fn us(taban: f64, us: f64) -> f64 {
    std::hint::black_box(taban).powf(us)
}

fn olcekli(x: f64, basamak: u32, islem: fn(f64) -> f64) -> f64 {
    if x.abs() >= 1e16 {
        return x;
    }
    let kuvvet = 10f64.powi(basamak as i32);
    islem(x * kuvvet) / kuvvet
}

pub fn bicim(x: f64, kalip: &str) -> String {
    if !x.is_finite() {
        return sonsuz(x).to_owned();
    }
    let (tam_kalip, ondalik_kalip) = kalip.split_once('.').unwrap_or((kalip, ""));
    let en_az_tam = tam_kalip.chars().filter(|c| *c == '0').count();
    let en_az_ondalik = ondalik_kalip.chars().filter(|c| *c == '0').count();
    let en_cok_ondalik = ondalik_kalip.len();

    let bilimsel = format!("{:.14e}", x.abs());
    let (govde, us) = bilimsel.split_once('e').unwrap_or((&bilimsel, "0"));
    let us: i32 = us.parse().unwrap_or(0);
    let mut basamaklar: Vec<u8> = govde
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect();
    let mut nokta = us + 1;
    if nokta < 0 {
        basamaklar.splice(0..0, std::iter::repeat_n(0, nokta.unsigned_abs() as usize));
        nokta = 0;
    }
    let kesim = nokta as usize + en_cok_ondalik;
    if kesim < basamaklar.len() {
        let yukari = basamaklar[kesim] >= 5;
        basamaklar.truncate(kesim);
        if yukari && artir(&mut basamaklar) {
            nokta += 1;
        }
    }
    basamaklar.resize(basamaklar.len().max(nokta as usize), 0);

    let metin = |d: &[u8]| -> String { d.iter().map(|b| char::from(b + b'0')).collect() };
    let (tam, ondalik) = basamaklar.split_at(nokta as usize);
    let tam = metin(tam);
    let mut ondalik = metin(ondalik).trim_end_matches('0').to_owned();
    while ondalik.len() < en_az_ondalik {
        ondalik.push('0');
    }
    let isaret = if x.is_sign_negative() { "-" } else { "" };
    let tam = format!("{:0>en_az_tam$}", tam.trim_start_matches('0'));
    if ondalik.is_empty() {
        format!("{isaret}{tam}")
    } else {
        format!("{isaret}{tam}.{ondalik}")
    }
}

fn artir(basamaklar: &mut Vec<u8>) -> bool {
    for b in basamaklar.iter_mut().rev() {
        if *b < 9 {
            *b += 1;
            return false;
        }
        *b = 0;
    }
    basamaklar.insert(0, 1);
    true
}

fn sonsuz(x: f64) -> &'static str {
    if x.is_nan() {
        "NaN"
    } else if x > 0.0 {
        "Infinity"
    } else {
        "-Infinity"
    }
}

pub fn genel(x: f64) -> String {
    if !x.is_finite() {
        return sonsuz(x).to_owned();
    }
    let bilimsel = format!("{x:e}");
    let (govde, us) = bilimsel.split_once('e').unwrap_or((&bilimsel, "0"));
    let us: i32 = us.parse().unwrap_or(0);
    if (-4..=16).contains(&us) {
        return format!("{x}");
    }
    let isaret = if us < 0 { '-' } else { '+' };
    format!("{govde}E{isaret}{:02}", us.unsigned_abs())
}
