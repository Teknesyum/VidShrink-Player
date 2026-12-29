use crate::engine::codec::HostPlatform;
use crate::json::Json;

pub const FILE_NAME: &str = "settings.json";
const DEFAULT_ON_WINDOWS: &str = "autoUpdateDefaultOn";
const DEFAULT_ON_MAC: &str = "autoUpdateDefaultOnMac";

trait Field: Sized {
    fn read(value: &Json) -> Option<Self>;
    fn write(&self) -> Option<Json>;
}

impl Field for bool {
    fn read(value: &Json) -> Option<Self> {
        value.as_bool()
    }
    fn write(&self) -> Option<Json> {
        Some((*self).into())
    }
}

impl Field for i32 {
    fn read(value: &Json) -> Option<Self> {
        value.as_i32()
    }
    fn write(&self) -> Option<Json> {
        Some((*self).into())
    }
}

impl Field for f64 {
    fn read(value: &Json) -> Option<Self> {
        value.as_f64().filter(|v| v.is_finite())
    }
    fn write(&self) -> Option<Json> {
        self.is_finite().then(|| (*self).into())
    }
}

impl Field for String {
    fn read(value: &Json) -> Option<Self> {
        value.as_str().map(str::to_owned)
    }
    fn write(&self) -> Option<Json> {
        Some(self.as_str().into())
    }
}

impl Field for Option<bool> {
    fn read(value: &Json) -> Option<Self> {
        value.as_bool().map(Some)
    }
    fn write(&self) -> Option<Json> {
        self.map(Json::from)
    }
}

impl Field for Option<String> {
    fn read(value: &Json) -> Option<Self> {
        value.as_str().map(|s| Some(s.to_owned()))
    }
    fn write(&self) -> Option<Json> {
        self.as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(Json::from)
    }
}

macro_rules! settings {
    ($($field:ident: $kind:ty = $default:expr, $key:literal;)+) => {
        #[derive(Debug, Clone, PartialEq)]
        pub struct Settings {
            pub auto_update: bool,
            $(pub $field: $kind,)+
        }

        impl Settings {
            pub fn defaults(platform: HostPlatform) -> Self {
                Self {
                    auto_update: default_on(platform),
                    $($field: $default,)+
                }
            }

            fn read_fields(&mut self, root: &Json) {
                $(if let Some(value) = root.get($key).and_then(Field::read) {
                    self.$field = value;
                })+
            }

            fn write_fields(&self, members: &mut Vec<(String, Json)>) {
                $(set(members, $key, self.$field.write());)+
            }
        }
    };
}

settings! {
    fast_gpu: Option<bool> = None, "fastGpu";
    language: Option<String> = None, "language";
    target_mb: f64 = 16.0, "targetMb";
    quality_target: f64 = 60.0, "qualityTarget";
    intent: i32 = 1, "intent";
    chip_size_capped: bool = true, "chipSizeCapped";
    codec: i32 = 0, "codec";
    may_lower_resolution: bool = true, "mayLowerResolution";
    fixed_resolution: i32 = 0, "fixedResolution";
    whatsapp_compatible: bool = false, "whatsAppCompatible";
    may_lower_fps: bool = true, "mayLowerFps";
    fill_policy: i32 = 0, "fillPolicy";
    hdr_policy: i32 = 0, "hdrPolicy";
    quality_mode: i32 = 0, "qualityMode";
    quality_value: i32 = 23, "qualityValue";
    container: i32 = 0, "container";
    convert_codec: i32 = 0, "convertCodec";
    convert_codec_name: Option<String> = None, "convertCodecName";
    resolution: i32 = 0, "resolution";
    custom_resolution: String = "1280x720".to_owned(), "customResolution";
    convert_fps: i32 = 0, "convertFps";
    custom_fps: String = "25".to_owned(), "customFps";
    convert_audio: i32 = 0, "convertAudio";
    audio_bitrate: String = "128".to_owned(), "audioBitrate";
    trim_start: String = String::new(), "trimStart";
    trim_end: String = String::new(), "trimEnd";
    share_target: i32 = 0, "shareTarget";
    share_retention: i32 = 0, "shareRetention";
}

impl Settings {
    pub fn read(text: &str, platform: HostPlatform) -> Self {
        let mut settings = Self::defaults(platform);
        if let Ok(root) = Json::parse(text) {
            if let Some(on) = root.get("autoUpdate").and_then(Json::as_bool) {
                settings.auto_update = on || migrates_off(&root, platform);
            }
            settings.read_fields(&root);
        }
        settings
    }

    pub fn merge_into(&self, existing: &str) -> String {
        let mut members = match Json::parse(existing) {
            Ok(Json::Obj(members)) => members,
            _ => Vec::new(),
        };
        set(&mut members, "autoUpdate", Some(self.auto_update.into()));
        set(&mut members, DEFAULT_ON_WINDOWS, Some(true.into()));
        set(&mut members, DEFAULT_ON_MAC, Some(true.into()));
        self.write_fields(&mut members);
        Json::Obj(members).to_indented()
    }
}

pub fn default_on(platform: HostPlatform) -> bool {
    platform != HostPlatform::Linux
}

pub fn migrates_off(root: &Json, platform: HostPlatform) -> bool {
    match platform {
        HostPlatform::Windows => root.get(DEFAULT_ON_WINDOWS).is_none(),
        HostPlatform::MacOs => root.get(DEFAULT_ON_MAC).is_none(),
        HostPlatform::Linux => false,
    }
}

fn set(members: &mut Vec<(String, Json)>, name: &str, value: Option<Json>) {
    let Some(value) = value else {
        members.retain(|(key, _)| key != name);
        return;
    };
    match members.iter().rposition(|(key, _)| key == name) {
        Some(at) => members[at].1 = value,
        None => members.push((name.to_owned(), value)),
    }
}
