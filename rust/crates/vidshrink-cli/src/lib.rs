use crate::text::pick;
use std::path::{Path, PathBuf};

use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::CodecPreference;
use vidshrink_core::engine::strategy::SpeedMode;
use vidshrink_core::engine::streams::{OutputContainer, container_of, extension_of};
use vidshrink_ffmpeg::attempts::EncodeResult;

#[macro_use]
pub mod text;

pub mod completion;
pub mod convert;
pub mod edit;
pub mod external;
pub mod profiles;
pub mod record;
pub mod remote;
pub mod report;
pub mod source_titles;
pub mod tuning;
pub mod watch;

const USAGE_TR: &str = "\
Kullanım:
  vidshrink kucult <dosya> --hedef <MB> [seçenekler]
  vidshrink plan <dosya> --hedef <MB> [seçenekler]
  vidshrink profiller [--disa-aktar DOSYA [--profil KİMLİK]]
  vidshrink izle <klasör> --cikti <klasör> --hedef <MB> [seçenekler]
  vidshrink donustur <dosya> [seçenekler]
  vidshrink teslim <proje> [seçenekler]
  vidshrink kaydet [seçenekler]
  vidshrink denetim <kayit-baslat|kayit-durdur|durum> [--json]
  vidshrink tamamlama <bash|zsh|fish|powershell>
  vidshrink --gunluk
  vidshrink --surum

kucult ve plan (plan yalnız kararı yazar, kodlamaz):

  --hedef, --target       hedef boyut: 25, 25MB, 1.5GB
  --kodek, --codec        auto, h264, hevc, av1, vp9 (varsayılan auto)
  --cikti, --output, -o   çıktı dosyası: .mp4 .mkv .webm .mov
  --hizli, --fast         ölçümü ve kodlamayı hızlı ayarla yap
  --olcumsuz, --no-measure  kaynağı örneklemeden karar ver
  --vmaf                  bitince çıktının kalitesini kaynağa göre ölç (yavaş)
  --kirp, --crop          siyah kenarları bulup kırp
  --kirpma-kipi, --crop-mode  otomatik, temkinli, yok ya da elle
  --kalite, --quality     --hedef yerine 1-100 arası kalite; boyutu bulur
  --profil, --profile     hazır ya da kendi profiliniz: discord-free
  --profil-dosyasi, --preset-file  VidShrink ya da HandBrake ön ayar dosyası
  --json                  sonucu JSON olarak yaz
  --crf                   kaliteyi sabitle, 0-63
  --on-ayar, --preset     kodlayıcı ön ayarı: slow, medium, p5...
  --modul, --modulus      ölçü katı: 2, 4, 8, 16
  --kes, --cut            yalnız bu aralık: 10-40, 0:10-0:40, 90-
  --bolum, --chapters     yalnız bu bölümler: 2 ya da 2-5
  --suzgec, --filters     görüntü süzgeçleri: crop=G:Y:X:Y, denoise...
  --ses-kodek, --audio-codec  aac, ac3, eac3, flac
  --ses-temizle, --denoise    ses gürültüsünü azalt
  --ses-normal, --loudnorm    ses yüksekliğini eşitle
  --ses-kazanc, --gain    ses kazancı, -20 ile 20 dB
  --ses-hizi, --arate     örnekleme hızı: 44.1, 48, auto
  --ses-drc, --drc        ses aralığını daralt, 0-4
  --meta-yok, --no-metadata   üst veriyi yazma
  --altyazi-dil, --subtitle-lang  yalnız bu diller: tur,eng
  --ilk-altyazi, --first-subtitle  yalnız ilk altyazı
  --altyazi, --subtitle   dışarıdan altyazı dosyası ekle (yinelenebilir)
  --yan-altyazi, --sidecar-subtitles  videonun yanındaki aynı adlı altyazıları ekle
  --ses-dosyasi, --audio-file  dışarıdan ses dosyası ekle
  --ses-degistir, --replace-audio  kaynağın sesi yerine o dosyayı koy
  --yak, --burn           kaynaktaki N. altyazıyı görüntüye yak
  --yak-srt, --yak-ass    bu altyazı dosyasını görüntüye yak
  --yak-yazi-tipi, --yak-boyut, --yak-kutu  yakılan altyazının biçimi
  --altyazi-tara, --subtitle-scan  yabancı konuşmaların altyazısını bulup yak
  --kare-hizi, --fps      en çok bu kare hızı, 1-240
  --sabit-kare, --cfr     sabit kare hızı yaz
  --tavan-kare, --pfr     değişken kare hızı, --kare-hizi tavan olur
  --oncelik, --priority   normal, normalin-alti, dusuk
  --is-parcacigi, --threads   kodlayıcı iş parçacığı, 1-64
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
  --json                  sonucu JSON olarak yaz
  --cikti, --output, -o   çıktı dosyası (png ve jpg'de klasör)

teslim (düzenleyici projesini videoya yazar):
  --kip, --mode           hizli, akilli ya da tam (varsayılan projedeki kip)
  --meta-yok, --no-metadata   etiketleri taşıma
  --json                  sonucu JSON olarak yaz
  --cikti, --output, -o   çıktı dosyası (varsayılan kaynağın yanı)

kaydet (kaydedicinin kayıtlı ayarlarıyla ekranı kaydeder, Ctrl+C ile biter):
  --sure, --duration      kaydın süresi: 90 ya da 1:30 (en çok 24 saat)
  --ayarlar, --settings   okunacak kaydedici ayar dosyası
  --json                  sonucu JSON olarak yaz
  --cikti, --output, -o   kayıt dosyası: .mp4, .mkv, .mov ya da .gif

denetim (--denetim-kanali ile açılmış pencerenin kaydını yönetir):
  kayit-baslat, kayit-durdur, durum
  --json                  pencerenin yanıtını JSON olarak yaz

--dil, --lang <tr|en>     her komutta: metinlerin dili (varsayılan sistemin dili)

Çıkış kodları: 0 hedefte, 1 hata, 2 hedefin altında kaldı, 3 hedefi aştı,
4 izlemede düşen ya da atlanan dosya var, 64 yanlış kullanım, 130 iptal
";

const USAGE_EN: &str = "\
Usage:
  vidshrink shrink <file> --target <MB> [options]
  vidshrink plan <file> --target <MB> [options]
  vidshrink presets [--export FILE [--profile ID]]
  vidshrink watch <folder> --output <folder> --target <MB> [options]
  vidshrink convert <file> [options]
  vidshrink export <project> [options]
  vidshrink record [options]
  vidshrink control <record-start|record-stop|status> [--json]
  vidshrink completion <bash|zsh|fish|powershell>
  vidshrink --log
  vidshrink --version

shrink and plan (plan only prints the decision, it does not encode):

  --hedef, --target       target size: 25, 25MB, 1.5GB
  --kodek, --codec        auto, h264, hevc, av1, vp9 (default auto)
  --cikti, --output, -o   output file: .mp4 .mkv .webm .mov
  --hizli, --fast         measure and encode with fast settings
  --olcumsuz, --no-measure  decide without sampling the source
  --vmaf                  measure the output quality against the source (slow)
  --kirp, --crop          find black bars and crop them
  --kirpma-kipi, --crop-mode  auto, conservative, none or custom
  --kalite, --quality     quality from 1 to 100 instead of --target; finds the size
  --profil, --profile     a built-in profile or your own: discord-free
  --profil-dosyasi, --preset-file  VidShrink or HandBrake preset file
  --json                  write the result as JSON
  --crf                   lock the quality, 0-63
  --on-ayar, --preset     encoder preset: slow, medium, p5...
  --modul, --modulus      size multiple: 2, 4, 8, 16
  --kes, --cut            only this range: 10-40, 0:10-0:40, 90-
  --bolum, --chapters     only these chapters: 2 or 2-5
  --suzgec, --filters     picture filters: crop=W:H:X:Y, denoise...
  --ses-kodek, --audio-codec  aac, ac3, eac3, flac
  --ses-temizle, --denoise    reduce audio noise
  --ses-normal, --loudnorm    even out the loudness
  --ses-kazanc, --gain    audio gain, -20 to 20 dB
  --ses-hizi, --arate     sample rate: 44.1, 48, auto
  --ses-drc, --drc        narrow the dynamic range, 0-4
  --meta-yok, --no-metadata   write no metadata
  --altyazi-dil, --subtitle-lang  only these languages: tur,eng
  --ilk-altyazi, --first-subtitle  only the first subtitle
  --altyazi, --subtitle   add an external subtitle file (repeatable)
  --yan-altyazi, --sidecar-subtitles  add subtitles of the same name beside the video
  --ses-dosyasi, --audio-file  add an external audio file
  --ses-degistir, --replace-audio  use that file instead of the source audio
  --yak, --burn           burn subtitle number N of the source into the picture
  --yak-srt, --yak-ass      burn this subtitle file
  --yak-yazi-tipi, --yak-boyut, --yak-kutu  style of the burned subtitle
  --altyazi-tara, --subtitle-scan  find and burn the subtitle for foreign speech
  --kare-hizi, --fps      at most this frame rate, 1-240
  --sabit-kare, --cfr     write a constant frame rate
  --tavan-kare, --pfr     variable frame rate with --fps as the ceiling
  --oncelik, --priority   normal, below-normal, low
  --is-parcacigi, --threads   encoder threads, 1-64
  --tarama, --scan       list the titles without encoding (--json works)
  --baslik, --title      title number
  --ana-icerik, --main-feature  pick the longest title
  --asgari-sure, --min-duration and --azami-sure, --max-duration  title length (s)

watch (shrinks videos that arrive in the folder, Ctrl+C stops it):
  --cikti, --output, -o   output folder, must differ from the watched one
  --aralik, --interval    seconds between two looks (default 2)
  --bir-kez, --once       exit when the files in the folder are done
  --target, --codec, --fast, --no-measure   same as shrink

convert:
  --kap, --container      mp4 mkv webm mov avi mxf gif webp avif apng png jpg
                          mp3 m4a wav flac opus ogg aiff ac3
  --kodek, --codec        h264 h265 vp9 av1 copy prores dnxhr or an ffmpeg name
  --crf | --bit-hizi, --bitrate   quality or kb/s (50-200000)
  --cozunurluk, --resolution      source, 720 or 1280x720
  --kare-hizi, --fps      source or 1-240
  --ses-kodek, --audio-codec      aac opus mp3 pcm flac ac3 eac3 copy none
  --ses-bit-hizi, --audio-bitrate kb/s (8-1536)
  --kes, --cut            10-25, 1:05-2:10, 100f-250f, 10-
  --kapak, --cover        cover picture (png, jpg)
  --etiket-baslik, --etiket-sanatci, --etiket-yil, --etiket-yorum  tags
  --meta-yok, --no-metadata   do not carry tags over
  --bolum-ekle 1:30=Name  add a chapter; --bolumsuz drops the chapters
  --onar, --repair        repackage a damaged file
  --ek-arguman, --extra-args  extra options for ffmpeg
  --json                  write the result as JSON
  --cikti, --output, -o   output file (a folder for png and jpg)

export (writes an editor project to a video):
  --kip, --mode           fast, smart or full (default the project's mode)
  --meta-yok, --no-metadata   do not carry tags over
  --json                  write the result as JSON
  --cikti, --output, -o   output file (default beside the source)

record (records the screen with the recorder's saved settings, Ctrl+C ends it):
  --sure, --duration      length: 90 or 1:30 (at most 24 hours)
  --ayarlar, --settings   recorder settings file to read
  --json                  write the result as JSON
  --cikti, --output, -o   recording file: .mp4, .mkv, .mov or .gif

control (drives the recording of a window opened with --control-channel):
  record-start, record-stop, status
  --json                  write the window's answer as JSON

--dil, --lang <tr|en>     with any command: text language (default the system's)

Exit codes: 0 on target, 1 error, 2 below the target, 3 above the target,
4 files failed or were skipped while watching, 64 wrong usage, 130 canceled
";

pub fn usage() -> &'static str {
    pick(USAGE_TR, USAGE_EN)
}

fn no_input() -> &'static str {
    pick("dosya verilmedi", "no input file given")
}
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
    pub target_mb: Option<f64>,
    pub codec: Codec,
    pub output: Option<PathBuf>,
    pub speed: SpeedMode,
    pub measure: bool,
    pub crop: Option<CropMode>,
    pub titles: source_titles::Options,
    pub tuning: tuning::Tuning,
    pub external: external::External,
    pub profile: Option<String>,
    pub preset_file: Option<PathBuf>,
    pub plan_only: bool,
    pub json_line: bool,
    pub vmaf: bool,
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
        Some("plan") => parse_options(&args[1..]).map(|request| Request {
            plan_only: true,
            ..request
        }),
        Some(other) => Err(say!(
            "bilinmeyen komut: {other}",
            "unknown command: {other}"
        )),
        None => Err(pick("komut verilmedi", "no command given").into()),
    }
}

fn parse_options(args: &[String]) -> Result<Request, String> {
    let mut args = args.iter();
    let (mut input, mut target, mut output) = (None, None, None);
    let mut codec = Codec::Auto;
    let mut titles = source_titles::Options::default();
    let mut tuning = tuning::Tuning::default();
    let mut external = external::External::default();
    let (mut profile, mut preset_file) = (None, None);
    let (mut speed, mut measure, mut vmaf) = (SpeedMode::default(), true, false);
    let (mut find_crop, mut crop_mode) = (false, None);
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| say!("{arg} bir değer bekliyor", "{arg} needs a value"))
        };
        if titles.parse(arg, &mut value)?
            || tuning.parse(arg, &mut value)?
            || external.parse(arg, &mut value)?
        {
            continue;
        }
        match arg.as_str() {
            "--hedef" | "--target" => {
                let v = value()?;
                target = Some(
                    parse_size(v)
                        .ok_or_else(|| say!("geçersiz boyut: {v}", "invalid size: {v}"))?,
                );
            }
            "--kodek" | "--codec" => {
                let v = value()?;
                codec = parse_codec(v)
                    .ok_or_else(|| say!("bilinmeyen kodek: {v}", "unknown codec: {v}"))?;
            }
            "--hizli" | "--fast" => speed = SpeedMode::Fast,
            "--olcumsuz" | "--no-measure" => measure = false,
            "--vmaf" => vmaf = true,
            "--profil" | "--profile" => profile = Some(value()?.trim().to_owned()),
            "--profil-dosyasi" | "--preset-file" => preset_file = Some(value()?.into()),
            "--kirp" | "--crop" => find_crop = true,
            "--kirpma-kipi" | "--crop-mode" => {
                let v = value()?;
                crop_mode = Some(match v.to_ascii_lowercase().as_str() {
                    "otomatik" | "auto" => CropChoice::Find(CropMode::Auto),
                    "temkinli" | "conservative" => CropChoice::Find(CropMode::Conservative),
                    "yok" | "none" => CropChoice::Off,
                    "elle" | "custom" => CropChoice::Manual,
                    _ => {
                        return Err(say!(
                            "bilinmeyen kırpma kipi: {v}",
                            "unknown crop mode: {v}"
                        ));
                    }
                });
            }
            "--cikti" | "--output" | "-o" => {
                let path = PathBuf::from(value()?);
                let known = path
                    .extension()
                    .is_some_and(|e| OUTPUT_EXTENSIONS.iter().any(|o| e.eq_ignore_ascii_case(o)));
                if !known {
                    return Err(say!(
                        "desteklenmeyen çıktı uzantısı: {}",
                        "unsupported output extension: {}",
                        path.display()
                    ));
                }
                output = Some(path);
            }
            other if other.starts_with('-') => {
                return Err(say!(
                    "bilinmeyen seçenek: {other}",
                    "unknown option: {other}"
                ));
            }
            other if input.is_none() => input = Some(PathBuf::from(other)),
            other => return Err(say!("fazladan değer: {other}", "unexpected value: {other}")),
        }
    }
    source_titles::Options {
        json: titles.json && titles.scan,
        ..titles
    }
    .validate()?;
    tuning.validate()?;
    external.check()?;
    if target.is_some() && tuning.quality.is_some() {
        return Err(pick(
            "--hedef ile --kalite birlikte verilemez",
            "--target and --quality cannot be combined",
        )
        .into());
    }
    if target.is_none()
        && tuning.quality.is_none()
        && profile.is_none()
        && preset_file.is_none()
        && !titles.scan
    {
        return Err(pick(
            "--hedef ya da --kalite verilmedi; --profil da olur",
            "--target or --quality is missing; --profile also works",
        )
        .into());
    }
    let crop = crop_choice(crop_mode, find_crop, tuning.filters.crop.is_some())?;
    Ok(Request {
        input: input.ok_or(no_input())?,
        target_mb: target,
        codec,
        output,
        speed,
        measure,
        crop,
        titles,
        tuning,
        external,
        profile,
        preset_file,
        plan_only: false,
        json_line: false,
        vmaf,
    })
}

#[derive(Clone, Copy)]
enum CropChoice {
    Find(CropMode),
    Off,
    Manual,
}

fn crop_choice(
    mode: Option<CropChoice>,
    find: bool,
    rectangle: bool,
) -> Result<Option<CropMode>, String> {
    match mode {
        Some(CropChoice::Off) if find || rectangle => Err(
            pick("--kirpma-kipi yok kırpmayı kapatır; --kirp ya da --suzgec crop= ile birlikte verilemez.", "--crop-mode none turns cropping off; it cannot be combined with --crop or --filters crop=.")
                .into(),
        ),
        Some(CropChoice::Off) => Ok(None),
        Some(CropChoice::Manual) if find => Err(
            pick("--kirpma-kipi elle yalnız elle verilen dikdörtgeni kullanır; --kirp ile birlikte verilemez.", "--crop-mode custom uses only the rectangle you give; it cannot be combined with --crop.")
                .into(),
        ),
        Some(CropChoice::Manual) if !rectangle => {
            Err(pick("--kirpma-kipi elle bir dikdörtgen ister: --suzgec crop=G:Y:X:Y ekleyin.", "--crop-mode custom needs a rectangle: add --filters crop=W:H:X:Y.").into())
        }
        Some(CropChoice::Manual) => Ok(None),
        _ if rectangle && (find || mode.is_some()) => Err(
            pick("siyah kenar yoklaması --suzgec crop= ile birlikte verilemez; elle kırpma için --kirpma-kipi elle yazın.", "black bar detection cannot be combined with --filters crop=; for a manual crop use --crop-mode custom.")
                .into(),
        ),
        Some(CropChoice::Find(mode)) => Ok(Some(mode)),
        None => Ok(find.then_some(CropMode::Auto)),
    }
}

impl Request {
    pub fn plan_options(&self) -> PlanOptions {
        let base = PlanOptions::default();
        self.tuning.apply(PlanOptions {
            target_mb: self.target_mb.unwrap_or(base.target_mb),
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
            ..base
        })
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
