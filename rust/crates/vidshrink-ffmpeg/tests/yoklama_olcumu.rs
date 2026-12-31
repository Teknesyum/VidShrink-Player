use vidshrink_core::engine::plan::{EncoderAvailability, EncoderProbeState};
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::performance_probe::HARDWARE_CANDIDATES;
use vidshrink_ffmpeg::tools::{Cancel, Tools};

#[test]
fn olculmemis_kodlayici_secilmeden_once_olculur() {
    let Ok(araclar) = Tools::locate(None) else {
        eprintln!("ATLANDI: ffmpeg yok");
        return;
    };
    let yetenek = Capabilities::load(&araclar, &Cancel::default()).unwrap();
    for ad in HARDWARE_CANDIDATES
        .into_iter()
        .chain(["libx264", "yok_boyle"])
    {
        let durum = yetenek.encoder_state(ad);
        let olcum = yetenek.probe(ad);
        assert_eq!(durum, olcum.state(), "{ad}");
        assert!(
            olcum.measured || durum == EncoderProbeState::Unmeasured,
            "{ad}"
        );
        assert_eq!(olcum.elapsed_ms, yetenek.probe(ad).elapsed_ms, "{ad}");
    }
    assert_eq!(
        yetenek.encoder_state("yok_boyle"),
        EncoderProbeState::NotWorking
    );
}
