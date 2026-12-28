use serde_json::{Value, json};
use vidshrink_core::engine::plan::EncodePlan;

pub fn notlar(plan: &EncodePlan) -> Vec<Value> {
    plan.reason_codes
        .iter()
        .map(|n| {
            let mut alanlar = json!({
                "width": n.width,
                "height": n.height,
                "fps": n.fps,
                "scalePercent": n.scale_percent,
                "crf": n.crf,
                "budgetCrf": n.budget_crf,
                "mb": n.mb,
                "targetMb": n.target_mb,
                "audioMb": n.audio_mb,
                "factor": n.factor,
                "score": n.score,
                "bppf": n.bppf,
                "detailExponent": n.detail_exponent,
                "requestedCodec": n.requested_codec,
                "fallbackCodec": n.fallback_codec,
                "bandLowerMb": n.band_lower_mb,
                "manualOverrideValue": n.manual_override_value,
                "engineWouldHaveChosen": n.engine_would_have_chosen,
            });
            let alan = alanlar.as_object_mut().unwrap();
            alan.retain(|_, v| !v.is_null() && v.as_f64() != Some(0.0));
            alan.insert("code".into(), format!("{:?}", n.code).into());
            alan.insert(
                "fallbackCause".into(),
                format!("{:?}", n.fallback_cause).into(),
            );
            alanlar
        })
        .collect()
}
