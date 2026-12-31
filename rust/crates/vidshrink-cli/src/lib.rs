use std::path::{Path, PathBuf};

use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::CodecPreference;
use vidshrink_core::engine::strategy::SpeedMode;
use vidshrink_core::engine::streams::{OutputContainer, container_of, extension_of};
use vidshrink_ffmpeg::attempts::EncodeResult;

pub mod convert;
pub mod edit;
pub mod source_titles;
pub mod watch;

pub const USAGE: &str = "\
Kullanım:
  vidshrink kucult <dosya> --hedef <MB> [seçenekler]
  vidshrink izle <klasör> --cikti <klasör> --hedef <MB> [seçenekler]
  vidshrink donustur <dosya> [seçenekler]
  vidshrink teslim <proje> [seçenekler]
  vidshrink --gunluk

kucult:

  --hedef, --target       hedef boyut: 25, 25MB, 1.5GB
  --kodek, --codec        auto, h264, hevc, av1, vp9 (varsayılan auto)
  --cikti, --output, -o   çıktı dosyası: .mp4 .mkv .webm .mov
  --hizli, --fast         ölçümü ve kodlamayı hızlı ayarla yap
  --olcumsuz, --no-measure  kaynağı örneklemeden karar ver
  --kirp, --crop          siyah kenarları bulup kırp
  --kirpma-kipi, --crop-mode  otomatik ya da temkinli
  --tarama, --scan       başlıkları listele, kodlama yapma (--json desteklenir)
  --baslik, --title      başlık numarası
  --ana-icerik, --main-feature  en uzun başlığı seç
  --asgari-sure, --min-duration ve --azami-sure, --max-duration  başlık süresi (sn)

izle (klasöre düşen videoları küçültür, Ctrl+C ile durur):
  --cikti, --output, -o   çıktı klasörü, izlenenden farklı olmalı
  --aralik, --interval    kaç saniyede bir bakılacağı (varsayılan 2)
  --bir-kez, --once       klasördekiler bitince çık
  --hedef, --kodek, --hizli, --olcumsuz   kucult ile aynı

donustur:
  --kap, --container      mp4 mkv webm mov avi mxf gif webp avif apng png jpg
                          mp3 m4a wav flac opus ogg aiff ac3
  --kodek, --codec        h264 h265 vp9 av1 copy prores dnxhr ya da ffmpeg adı
  --crf | --bit-hizi, --bitrate   kalite ya da kb/s (50-200000)
  --cozunurluk, --resolution      kaynak, 720 ya da 1280x720
  --kare-hizi, --fps      kaynak ya da 1-240
  --ses-kodek, --audio-codec      aac opus mp3 pcm flac ac3 eac3 copy yok
  --ses-bit-hizi, --audio-bitrate kb/s (8-1536)
  --kes, --cut            10-25, 1:05-2:10, 100f-250f, 10-
  --kapak, --cover        kapak resmi (png, jpg)
  --etiket-baslik, --etiket-sanatci, --etiket-yil, --etiket-yorum
  --meta-yok, --no-metadata   etiketleri taşıma
  --bolum-ekle 1:30=Ad    bölüm ekle; --bolumsuz bölümleri atar
  --onar, --repair        bozuk dosyayı yeniden paketle
  --ek-arguman, --extra-args  ffmpeg'e eklenecek seçenekler
  --cikti, --output, -o   çıktı dosyası (png ve jpg'de klasör)

teslim (düzenleyici projesini videoya yazar):
  --kip, --mode           hizli, akilli ya da tam (varsayılan projedeki kip)
  --meta-yok, --no-metadata   etiketleri taşıma
  --json                  sonucu JSON olarak yaz
  --cikti, --output, -o   çıktı dosyası (varsayılan kaynağın yanı)

Çıkış kodları: 0 hedefte, 1 hata, 2 hedefin altında kaldı, 3 hedefi aştı,
4 izlemede düşen ya da atlanan dosya var, 64 yanlış kullanım, 130 iptal
";

const NO_INPUT: &str = "dosya verilmedi";
const OUTPUT_EXTENSIONS: [&str; 4] = ["mp4", "mkv", "webm", "mov"];

pub mod exit {
    pub const IN_BAND: u8 = 0;
    pub const ERROR: u8 = 1;
    pub const UNDER_BAND: u8 = 2;
    pub const CEILING_EXCEEDED: u8 = 3;
    pub const WATCH_FAILURES: u8 = 4;
    pub const USAGE: u8 = 64;
    pub const CANCELED: u8 = 130;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Codec {
    #[default]
    Auto,
    H264,
    Hevc,
    Av1,
    Vp9,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropMode {
    Auto,
    Conservative,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub input: PathBuf,
    pub target_mb: f64,
    pub codec: Codec,
    pub output: Option<PathBuf>,
    pub speed: SpeedMode,
    pub measure: bool,
    pub crop: Option<CropMode>,
    pub titles: source_titles::Options,
}

pub fn parse_size(text: &str) -> Option<f64> {
    let lower = text.trim().to_ascii_lowercase();
    let (number, factor) = if let Some(n) = lower.strip_suffix("gb") {
        (n, 1024.0)
    } else {
        let n = lower.strip_suffix("mb").or(lower.strip_suffix('m'));
        (n.unwrap_or(&lower), 1.0)
    };
    let mb = number.trim().replace(',', ".").parse::<f64>().ok()? * factor;
    (mb.is_finite() && mb > 0.0).then_some(mb)
}

pub fn parse_codec(text: &str) -> Option<Codec> {
    Some(match text.trim().to_ascii_lowercase().as_str() {
        "auto" | "otomatik" => Codec::Auto,
        "h264" | "avc" | "x264" => Codec::H264,
        "hevc" | "h265" | "x265" => Codec::Hevc,
        "av1" => Codec::Av1,
        "vp9" | "libvpx-vp9" => Codec::Vp9,
        _ => return None,
    })
}

pub fn parse(args: &[String]) -> Result<Request, String> {
    match args.first().map(String::as_str) {
        Some("kucult" | "shrink") => parse_options(&args[1..]),
        Some(other) => Err(format!("bilinmeyen komut: {other}")),
        None => Err("komut verilmedi".into()),
    }
}

fn parse_options(args: &[String]) -> Result<Request, String> {
    let mut args = args.iter();
    let (mut input, mut target, mut output) = (None, None, None);
    let mut codec = Codec::Auto;
    let mut titles = source_titles::Options::default();
    let (mut speed, mut measure, mut crop) = (SpeedMode::default(), true, None);
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("{arg} bir değer bekliyor"))
        };
        if titles.parse(arg, &mut value)? {
            continue;
        }
        match arg.as_str() {
            "--hedef" | "--target" => {
                let v = value()?;
                target = Some(parse_size(v).ok_or_else(|| format!("geçersiz boyut: {v}"))?);
            }
            "--kodek" | "--codec" => {
                let v = value()?;
                codec = parse_codec(v).ok_or_else(|| format!("bilinmeyen kodek: {v}"))?;
            }
            "--hizli" | "--fast" => speed = SpeedMode::Fast,
            "--olcumsuz" | "--no-measure" => measure = false,
            "--kirp" | "--crop" => crop = crop.or(Some(CropMode::Auto)),
            "--kirpma-kipi" | "--crop-mode" => {
                let v = value()?;
                crop = Some(match v.to_ascii_lowercase().as_str() {
                    "otomatik" | "auto" => CropMode::Auto,
                    "temkinli" | "conservative" => CropMode::Conservative,
                    _ => return Err(format!("bilinmeyen kırpma kipi: {v}")),
                });
            }
            "--cikti" | "--output" | "-o" => {
                let path = PathBuf::from(value()?);
                let known = path
                    .extension()
                    .is_some_and(|e| OUTPUT_EXTENSIONS.iter().any(|o| e.eq_ignore_ascii_case(o)));
                if !known {
                    return Err(format!("desteklenmeyen çıktı uzantısı: {}", path.display()));
                }
                output = Some(path);
            }
            other if other.starts_with('-') => return Err(format!("bilinmeyen seçenek: {other}")),
            other if input.is_none() => input = Some(PathBuf::from(other)),
            other => return Err(format!("fazladan değer: {other}")),
        }
    }
    titles.validate()?;
    Ok(Request {
        input: input.ok_or(NO_INPUT)?,
        target_mb: target.ok_or("--hedef verilmedi")?,
        codec,
        output,
        speed,
        measure,
        crop,
        titles,
    })
}

impl Request {
    pub fn plan_options(&self) -> PlanOptions {
        PlanOptions {
            target_mb: self.target_mb,
            speed_mode: self.speed,
            codec: match self.codec {
                Codec::H264 => CodecPreference::Compatible,
                Codec::Av1 => CodecPreference::MaxCompression,
                _ => CodecPreference::Auto,
            },
            locked_codec: match self.codec {
                Codec::Hevc => Some("libx265".into()),
                Codec::Vp9 => Some("libvpx-vp9".into()),
                _ => None,
            },
            delivered_container: self
                .output
                .as_ref()
                .map(|o| container_of(&o.to_string_lossy())),
            ..PlanOptions::default()
        }
    }
}

pub fn unique_output(
    input: &Path,
    suffix: &str,
    extension: &str,
    taken: impl Fn(&Path) -> bool,
) -> PathBuf {
    let name = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cut = name.len().saturating_sub(suffix.len());
    let stem = match name.get(cut..) {
        Some(tail) if tail.eq_ignore_ascii_case(suffix) => &name[..cut],
        _ => &name,
    };
    let mut candidate = input.with_file_name(format!("{stem}{suffix}.{extension}"));
    let mut index = 2;
    while candidate == input || taken(&candidate) {
        candidate = input.with_file_name(format!("{stem}{suffix}_{index}.{extension}"));
        index += 1;
    }
    candidate
}

pub fn carried_output(output: &Path, plan_container: OutputContainer) -> PathBuf {
    let asked = container_of(&output.to_string_lossy());
    if asked == OutputContainer::WebM && plan_container != OutputContainer::WebM {
        output.with_extension(extension_of(plan_container))
    } else {
        output.to_path_buf()
    }
}

pub fn exit_code(result: &EncodeResult) -> u8 {
    if result.ceiling_exceeded {
        exit::CEILING_EXCEEDED
    } else if !result.success {
        exit::ERROR
    } else if result.under_band {
        exit::UNDER_BAND
    } else {
        exit::IN_BAND
    }
}
