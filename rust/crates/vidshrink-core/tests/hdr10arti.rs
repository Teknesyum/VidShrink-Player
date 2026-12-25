use serde_json::Value;
use vidshrink_core::engine::hdr10plus::from_ffprobe;

#[test]
fn hdr10_arti_json_csharp_ile_ayni() {
    let (mut toplam, mut kabul) = (0, 0);
    for satir in include_str!("veri/hdr10arti.jsonl").lines() {
        let v: Value = serde_json::from_str(satir).unwrap();
        let sonuc = from_ffprobe(v["girdi"].as_str().unwrap());
        assert_eq!(sonuc.json.as_deref(), v["json"].as_str(), "satır {toplam}");
        assert_eq!(Some(sonuc.frames as u64), v["frames"].as_u64());
        assert_eq!(
            Some(sonuc.hdr10_plus_frames as u64),
            v["hdr10PlusFrames"].as_u64()
        );
        toplam += 1;
        kabul += usize::from(sonuc.json.is_some());
    }
    assert_eq!(toplam, 200);
    assert!(kabul > 50 && kabul < 190, "{kabul}");
}
