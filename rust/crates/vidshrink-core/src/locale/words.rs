pub(super) const SMALL_WORDS: &[(&str, &[&str])] = &[
    ("tr", &["ve", "veya", "ile", "ki", "da", "de"]),
    (
        "pt",
        &[
            "e", "ou", "de", "do", "da", "dos", "das", "em", "no", "na", "nos", "nas", "para",
            "por", "com", "o", "a", "os", "as", "um", "uma", "ao", "à",
        ],
    ),
    (
        "es",
        &[
            "y", "e", "o", "u", "de", "del", "el", "la", "los", "las", "en", "para", "por", "con",
            "un", "una", "a", "al",
        ],
    ),
    (
        "fr",
        &[
            "et", "ou", "de", "du", "des", "le", "la", "les", "en", "pour", "par", "avec", "un",
            "une", "à", "au", "aux", "sur", "d", "l",
        ],
    ),
    (
        "it",
        &[
            "e", "ed", "o", "di", "del", "della", "dei", "delle", "da", "in", "per", "con", "il",
            "lo", "la", "i", "gli", "le", "un", "una", "a", "al", "su",
        ],
    ),
    (
        "de",
        &[
            "und", "oder", "von", "vom", "zu", "zum", "zur", "mit", "für", "im", "in", "an", "am",
            "auf", "der", "die", "das", "den", "dem", "des", "ein", "eine",
        ],
    ),
    (
        "nl",
        &[
            "en", "of", "van", "de", "het", "een", "in", "op", "voor", "met", "te", "aan",
        ],
    ),
    (
        "ro",
        &[
            "și", "sau", "de", "din", "la", "cu", "pentru", "în", "pe", "a", "al",
        ],
    ),
    (
        "sv",
        &[
            "och", "eller", "av", "för", "med", "i", "på", "till", "en", "ett",
        ],
    ),
    (
        "da",
        &[
            "og", "eller", "af", "for", "med", "i", "på", "til", "en", "et",
        ],
    ),
    (
        "nb",
        &[
            "og", "eller", "av", "for", "med", "i", "på", "til", "en", "et",
        ],
    ),
    (
        "pl",
        &[
            "i", "a", "lub", "oraz", "w", "we", "z", "ze", "na", "do", "dla", "od", "o",
        ],
    ),
    (
        "cs",
        &[
            "a", "i", "nebo", "v", "ve", "z", "ze", "na", "do", "pro", "s", "se", "o", "k",
        ],
    ),
    (
        "sk",
        &[
            "a", "i", "alebo", "v", "vo", "z", "zo", "na", "do", "pre", "s", "so", "o", "k",
        ],
    ),
    (
        "sl",
        &["in", "ali", "v", "z", "s", "na", "do", "za", "o", "k", "iz"],
    ),
    (
        "hr",
        &[
            "i", "ili", "u", "s", "sa", "na", "do", "za", "o", "k", "iz", "od",
        ],
    ),
    (
        "sr",
        &[
            "i", "ili", "u", "s", "sa", "na", "do", "za", "o", "k", "iz", "od",
        ],
    ),
    ("hu", &["és", "vagy", "a", "az", "egy"]),
    ("fi", &["ja", "tai"]),
    ("et", &["ja", "või"]),
    ("lt", &["ir", "ar", "arba", "su", "į", "iš", "be"]),
    ("lv", &["un", "vai", "ar", "no", "uz", "par"]),
    (
        "id",
        &["dan", "atau", "di", "ke", "dari", "untuk", "dengan", "yang"],
    ),
    (
        "ms",
        &["dan", "atau", "di", "ke", "dari", "untuk", "dengan", "yang"],
    ),
    ("sw", &["na", "au", "ya", "wa", "za", "la", "cha", "kwa"]),
    ("vi", &["và", "hoặc", "của", "cho", "với", "trong", "để"]),
    (
        "ru",
        &[
            "и", "или", "в", "во", "на", "с", "со", "к", "ко", "по", "для", "из", "от", "о", "об",
            "до",
        ],
    ),
    (
        "uk",
        &[
            "і", "й", "та", "або", "в", "у", "на", "з", "із", "зі", "до", "для", "від", "по", "о",
            "про",
        ],
    ),
    (
        "bg",
        &[
            "и", "или", "в", "във", "на", "с", "със", "към", "по", "за", "от", "до", "о",
        ],
    ),
    (
        "el",
        &[
            "και", "ή", "ο", "η", "το", "οι", "τα", "του", "της", "των", "στο", "στη", "στην",
            "στον", "στα", "σε", "με", "για", "από", "ένα", "μια",
        ],
    ),
];

pub(super) const NAMES: &[(&str, &str)] = &[
    ("ffmpeg", "FFmpeg"),
    ("mp4", "MP4"),
    ("mp3", "MP3"),
    ("m4a", "M4A"),
    ("wav", "WAV"),
    ("flac", "FLAC"),
    ("mkv", "MKV"),
    ("mov", "MOV"),
    ("avi", "AVI"),
    ("gif", "GIF"),
    ("webm", "WebM"),
    ("webp", "WebP"),
    ("avif", "AVIF"),
    ("apng", "APNG"),
    ("pcm", "PCM"),
    ("crf", "CRF"),
    ("json", "JSON"),
    ("gpu", "GPU"),
    ("storage", "storage"),
    ("uguu", "uguu"),
    ("cpu", "CPU"),
    ("api", "API"),
    ("hdr", "HDR"),
    ("sdr", "SDR"),
    ("av1", "AV1"),
    ("vp9", "VP9"),
    ("whatsapp", "WhatsApp"),
    ("vidshrink", "VidShrink"),
    ("teknesyum", "Teknesyum"),
    ("windows", "Windows"),
];

pub(super) const VERBATIM: &[&str] = &[
    "ms",
    "kB",
    "MB",
    "GB",
    "kbps",
    "Mbps",
    "fps",
    "Hz",
    "kHz",
    "dB",
    "px",
    "libx264",
    "libx265",
    "libsvtav1",
    "libvpx",
    "libopus",
    "libmp3lame",
    "libvmaf",
    "h264_nvenc",
    "hevc_nvenc",
    "av1_nvenc",
    "h264_qsv",
    "hevc_qsv",
    "av1_qsv",
    "h264_amf",
    "hevc_amf",
    "av1_amf",
    "h264_mf",
    "hevc_mf",
    "av1_mf",
    "h264_videotoolbox",
    "hevc_videotoolbox",
    "h264_vaapi",
    "hevc_vaapi",
    "av1_vaapi",
    "prores_ks",
    "dnxhd",
    "aac",
    "opus",
];

pub(super) const FUNCTION_WORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "nor", "of", "to", "in", "into", "on", "at", "by", "for",
    "from", "with", "without", "than", "as", "if", "so", "it", "its", "this", "that", "these",
    "those", "they", "them", "you", "your", "is", "are", "was", "were", "be", "will", "would",
    "can", "may", "does", "do", "what", "why", "how", "when", "where", "which", "who", "ve",
    "veya", "ile", "ki", "da", "de", "ya", "ama", "ancak", "cunku", "çünkü", "icin", "için",
    "gibi", "kadar", "gore", "göre", "her", "bir", "bu", "su", "şu", "ne", "neden", "niye",
    "nasil", "nasıl", "hangi", "kim", "nerede", "hep", "daha",
];

pub(super) const VALIDATION: &[(&str, &str)] = &[
    (
        "Trim times must use HH:MM:SS format.",
        "main.validation.trim-format",
    ),
    (
        "Start time cannot be negative.",
        "main.validation.start-negative",
    ),
    (
        "End time must be greater than zero.",
        "main.validation.end-zero",
    ),
    (
        "End time must be after start time.",
        "main.validation.end-before-start",
    ),
    (
        "Start time must be before the end of the source.",
        "main.validation.start-past-end",
    ),
    (
        "Resolution dimensions must be positive.",
        "main.validation.size-positive",
    ),
    (
        "Resolution dimensions must be even for the selected pixel format.",
        "main.validation.size-even",
    ),
    (
        "Frame rate must be greater than zero.",
        "main.validation.fps-zero",
    ),
    (
        "Stream copy cannot change resolution or frame rate.",
        "main.validation.copy-fixed",
    ),
    (
        "GIF requires video encoding and cannot use stream copy.",
        "main.validation.gif-copy",
    ),
    (
        "Image sequence output requires video encoding and cannot use stream copy.",
        "main.validation.sequence-copy",
    ),
    (
        "Burning subtitles requires video encoding.",
        "main.validation.burn-encode",
    ),
    (
        "The source has no audio stream to copy.",
        "main.validation.no-audio-copy",
    ),
    (
        "The source has no video stream; choose an audio container.",
        "main.validation.no-video-container",
    ),
    (
        "The source has no audio stream to extract.",
        "main.validation.no-audio-extract",
    ),
    (
        "The trim end must come after the trim start.",
        "main.validation.trim-order",
    ),
    (
        "No audio track is selected.",
        "main.validation.no-audio-selected",
    ),
    (
        "Audio channel count must be positive.",
        "main.validation.audio-channels-positive",
    ),
    (
        "The MXF container carries only 48000 Hz audio.",
        "main.validation.mxf-sample-rate",
    ),
    (
        "GIF palette colors must be between 2 and 256.",
        "main.validation.gif-colors",
    ),
    (
        "GIF loop count must be between -1 and 65535.",
        "main.validation.gif-loop",
    ),
    (
        "The GIF dither mode is not supported.",
        "main.validation.gif-dither",
    ),
    (
        "Cover art must be a PNG or JPEG image.",
        "main.validation.cover-image",
    ),
    (
        "Cover art can be written only to MP4 or MKV.",
        "main.validation.cover-container",
    ),
    (
        "Cover art in MP4 requires video stream copy.",
        "main.validation.cover-copy",
    ),
    (
        "Making video from audio needs an H.264, H.265, VP9 or AV1 encoder.",
        "main.validation.audio-video-codec",
    ),
    (
        "The audio file has no embedded cover; pick a cover image.",
        "main.validation.audio-video-cover",
    ),
];
