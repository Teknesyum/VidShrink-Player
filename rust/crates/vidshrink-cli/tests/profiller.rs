use std::path::Path;

use vidshrink_cli::{parse, profiles, watch};
use vidshrink_core::engine::plan::CodecPreference;
use vidshrink_core::engine::presets::{self, PresetProfile};

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn user_profile() -> PresetProfile {
    let mut profile = presets::find(presets::built_in(), "size-25")
        .unwrap()
        .clone();
    profile.id = "benim".into();
    profile.name = Some("Bizim Arşiv".into());
    profile.kind = presets::PresetKind::User;
    profile.chip = None;
    profile
}

#[test]
fn profil_hedefi_verir_acik_secenek_onu_ezer() {
    let request = parse(&words("kucult a.mp4 --profil discord-free")).unwrap();
    let found = profiles::resolve(&request, None).unwrap().profile;
    let options = request.plan_options_with(found.as_ref());
    assert_eq!(options.target_mb, 20.0);
    assert_eq!(options.codec, CodecPreference::Compatible);

    let request = parse(&words(
        "kucult a.mp4 --profil discord-free --hedef 7 --kodek hevc",
    ))
    .unwrap();
    let options = request.plan_options_with(found.as_ref());
    assert_eq!(options.target_mb, 7.0);
    assert_eq!(options.locked_codec.as_deref(), Some("libx265"));
}

#[test]
fn profil_meta_secimini_silmez() {
    let request = parse(&words("kucult a.mp4 --profil size-25 --meta-yok")).unwrap();
    let found = profiles::resolve(&request, None).unwrap().profile;
    assert!(request.plan_options_with(found.as_ref()).drop_metadata);
}

#[test]
fn eksik_ve_bilinmeyen_profil_reddedilir() {
    let resolve = |text: &str| profiles::resolve(&parse(&words(text)).unwrap(), None).unwrap_err();
    assert!(resolve("kucult a.mp4 --profil yok").contains("bilinmeyen profil: yok"));
    assert!(resolve("kucult a.mp4 --profil archive").contains("hedef boyut yok"));
    assert!(resolve("kucult a.mp4 --profil-dosyasi olmayan.json").contains("okunamadı"));
    assert!(parse(&words("kucult a.mp4")).is_err());
}

#[test]
fn dosyadaki_profil_disa_aktarilip_okunur() {
    let folder = std::env::temp_dir().join(format!("vidshrink-profil-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("benim.json");
    let user = [user_profile()];
    let picked = profiles::select_export(&user, &["bizim arşiv".into()]).unwrap();
    vidshrink_ffmpeg::preset_files::export(&path, &picked).unwrap();
    let mut request = parse(&words("plan a.mp4 --profil benim --json")).unwrap();
    assert!(request.plan_only && request.titles.json);
    request.preset_file = Some(path);
    let found = profiles::resolve(&request, None);
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(found.unwrap().profile.unwrap().target_mb, Some(25.0));
}

#[test]
fn disa_aktarma_yalniz_kendi_profilini_alir() {
    let user = [user_profile()];
    let error = |ids: &[&str]| {
        let ids: Vec<_> = ids.iter().map(|s| (*s).to_owned()).collect();
        profiles::select_export(&user, &ids).unwrap_err()
    };
    assert!(error(&["discord-free"]).contains("yerleşik"));
    assert!(error(&["yok"]).contains("bilinmeyen"));
    assert!(profiles::select_export(&[], &[]).is_err());
    assert!(profiles::parse(&words("--profil benim")).is_err());
    assert_eq!(
        profiles::parse(&words("--disa-aktar x.json --profil benim"))
            .unwrap()
            .export
            .as_deref(),
        Some(Path::new("x.json"))
    );
}

#[test]
fn liste_her_yerlesik_profili_adiyla_yazar() {
    let text = profiles::listing(&[user_profile()]);
    for profile in presets::built_in() {
        assert!(
            text.contains(&format!("  {} ", profile.id)),
            "{}",
            profile.id
        );
        assert_ne!(profiles::display_name(profile), profile.id);
    }
    assert!(text.contains("Kendi profilleriniz\n  benim"));
}

#[test]
fn izle_profili_ve_tek_satir_jsonu_tasir() {
    let request = watch::parse(&words("gelen --cikti giden --profil size-8 --json")).unwrap();
    assert_eq!(request.shrink.profile.as_deref(), Some("size-8"));
    assert!(request.shrink.json_line && request.shrink.titles.json);
}
