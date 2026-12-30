use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use vidshrink_recorder::{arguments as cmd, audio, auto_plan as auto, geometry as geom, hdr, *};

fn field<T: DeserializeOwned>(value: &Value, name: &str) -> T {
    serde_json::from_value(value[name].clone()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap()
}

fn number(value: &Value, name: &str) -> f64 {
    value[name].as_f64().unwrap()
}

fn command(result: Result<Vec<String>, cmd::RecorderError>) -> Value {
    match result {
        Ok(args) => json!({"args": args, "error": null}),
        Err(error) => json!({"args": null, "error": error.to_string()}),
    }
}

fn request_changes(input: &Value, request: RecorderRequest) -> Value {
    let Value::Object(mut fields) = json!(request) else {
        unreachable!()
    };
    fields.retain(|key, value| first_difference(&input[key], value, "").is_some());
    Value::Object(fields)
}

fn recorder_case(input: &Value) -> Value {
    let r: RecorderRequest = field(input, "request");
    let path = text(input, "cikti");
    let (chosen, reason) = hdr::choose_capture(r.clone(), true);
    let (fallback, fallback_reason) = hdr::choose_capture(r.clone(), false);
    let available: Vec<String> = field(input, "available");
    let (hdr_choice, outcome) =
        hdr::with_hdr_codec(r.clone(), |name| available.iter().any(|c| c == name));
    let (hdr_fallback, fallback_outcome) = hdr::with_hdr_codec(r.clone(), |_| false);
    let dda = hdr::ddagrab_target(&r).map(|(o, local)| json!({"index": o.index, "local": local}));
    json!({
        "errors": cmd::validate_messages(&r, path),
        "ffmpeg": command(cmd::build(&r, path)),
        "snapshot": command(cmd::build_snapshot(&r, "kare.png")),
        "probe": command(cmd::build_ddagrab_probe(&r)),
        "raw": command(cmd::build_frame_grab(&r, "kare.raw")),
        "blocker": hdr::ddagrab_blocker(&r),
        "dda": dda,
        "area": geom::capture_area(&r),
        "clipped": hdr::window_clipped(&r),
        "masks": geom::mask_boxes(&r),
        "keepsFrame": cmd::keeps_device_frame(&r),
        "capture": {"changes": request_changes(&input["request"], chosen), "reason": reason},
        "fallback": {"changes": request_changes(&input["request"], fallback), "reason": fallback_reason},
        "hdrChoice": {"changes": request_changes(&input["request"], hdr_choice), "outcome": outcome},
        "hdrFallback": {"changes": request_changes(&input["request"], hdr_fallback), "outcome": fallback_outcome},
        "hdrCapture": hdr::hdr_capture(&r),
        "hdrLost": hdr::hdr_lost(&r),
        "tonemap": hdr::hdr_tonemap_capture(&r),
        "tonemapMissing": hdr::hdr_tonemap_missing(&r),
        "hdrOnGdi": hdr::hdr_on_gdigrab(&r),
        "white": hdr::sdr_white(&r),
        "whiteAssumed": hdr::sdr_white_assumed(&r),
        "peak": hdr::peak_nits(&r),
        "hdrStatic": hdr::hdr_static(&r)
    })
}

fn audio_case(input: &Value) -> Value {
    let selection = field(input, "selection");
    let listed: Vec<audio::AudioCaptureDevice> = field(input, "listed");
    let options = field(input, "options");
    let result = audio::build(
        &selection,
        &listed,
        field(input, "first"),
        field(input, "layout"),
        options,
    );
    let (plan, reason) = match result {
        Ok(plan) => (plan, None),
        Err(error) => (audio::AudioCapturePlan::default(), Some(error.to_string())),
    };
    json!({
        "ok": reason.is_none(), "plan": plan, "reason": reason, "chain": audio::filter_chain(options),
        "ptt": audio::uses_push_to_talk(Some(&plan)), "loopback": audio::uses_loopback(Some(&plan))
    })
}

fn codec_case(codec: &str) -> Value {
    let pixels: Vec<_> = cmd::PIXEL_FORMATS.iter().map(|format| json!({
        "format": format, "argument": cmd::pixel_format_argument(codec, format), "vp9": cmd::vp9_profile_for(format)
    })).collect();
    json!({
        "profiles": cmd::profiles_for(codec), "tunes": cmd::tunes_for(codec),
        "formats": cmd::pixel_formats_for(codec), "hevcOrder": hdr::hdr_hevc_order(codec),
        "preset": auto::preset_for(codec), "pixels": pixels
    })
}

fn auto_case(input: &Value) -> Value {
    let machine = auto::RecorderMachine {
        capture_width: field(input, "captureWidth"),
        capture_height: field(input, "captureHeight"),
        refresh_hz: text(input, "refreshHz").parse().unwrap(),
        cpu_cores: field(input, "cpuCores"),
        working_encoders: field(input, "workingEncoders"),
        max_capture_fps: field(input, "maxCaptureFps"),
    };
    let r: RecorderRequest = field(input, "request");
    let choices = auto::candidates(&machine);
    let applied: Vec<_> = choices
        .iter()
        .map(|choice| auto::apply(r.clone(), choice))
        .collect();
    json!({"choices": choices, "applied": applied})
}

fn path_case(input: &Value) -> Value {
    let container: RecorderContainer = field(input, "container");
    let path = text(input, "path");
    let existing: Vec<String> = field(input, "exists");
    let request = RecorderRequest {
        container,
        ..RecorderRequest::default()
    };
    let capture = cmd::matroska_capture_path(path);
    json!({
        "ext": cmd::extension(container), "parsed": cmd::container_of(path),
        "capture": cmd::capture_path(path, container), "captureContainer": cmd::capture_container(container),
        "request": cmd::capture_request(request.clone()), "inMatroska": cmd::captures_in_matroska(&request),
        "survives": cmd::survives_kill(container), "generated": capture,
        "delivery": cmd::matroska_delivery_path(path, ".mov"),
        "marked": cmd::is_matroska_capture(path),
        "remux": cmd::remux_target(path, |name| existing.iter().any(|s| s == name)),
        "recovered": cmd::recovery_target(path, container, |name| existing.iter().any(|s| s == name)),
        "built": command(cmd::build_remux_to_mp4(path, "hedef.mp4")),
        "invalid": command(cmd::build_remux_to_mp4(path, "hedef.mov")),
        "delivered": cmd::build_matroska_delivery(&capture, "hedef.mov"),
        "audioCodecs": cmd::audio_codecs_for(container)
    })
}

fn outcome(kind: &str, input: &Value) -> Value {
    match kind {
        "komut" => recorder_case(input),
        "ses" => audio_case(input),
        "kodek" => codec_case(text(input, "codec")),
        "oto" => auto_case(input),
        "yol" => path_case(input),
        "butce" => {
            let budget = auto::RecorderBudget::from(
                field(input, "mb"),
                field(input, "seconds"),
                field(input, "tracks"),
            );
            json!({"budget": budget, "applied": auto::apply_budget(field(input, "request"), budget)})
        }
        "bolme" => {
            let r: RecorderRequest = field(input, "request");
            let before = field(input, "before");
            let written = number(input, "written");
            json!({
                "segment": cmd::for_segment(r.clone(), before, written),
                "continues": cmd::natural_exit_continues(&r, before, written, field(input, "exit"))
            })
        }
        "ses-sabitleri" => json!({
            "open": audio::push_to_talk_command(true), "closed": audio::push_to_talk_command(false),
            "firstAudio": cmd::audio_first_input_index_for(RecorderTargetKind::AudioOnly),
            "firstVideo": cmd::audio_first_input_index_for(RecorderTargetKind::Screen)
        }),
        "piksel" => json!(cmd::stored_pixel_format(input["pixel"].as_str())),
        "kirpma" => {
            let window = geom::LogicalRect {
                x: number(input, "x"),
                y: number(input, "y"),
                width: number(input, "w"),
                height: number(input, "h"),
            };
            let screen = geom::LogicalRect {
                x: number(input, "s"),
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            };
            json!(geom::window_crop(window, screen, number(input, "scale")))
        }
        "monitor" => {
            let displays: Vec<ScreenBounds> = field(input, "displays");
            let region = field(input, "region");
            json!({"screen": geom::screen_of(&displays, region), "covered": geom::covered(&displays, region), "union": geom::union(&displays)})
        }
        "kamera-yerlesimi" => {
            let area = field(input, "area");
            let place = field(input, "place");
            let shape = field(input, "shape");
            json!({
                "rect": geom::webcam_rect(area, place, shape), "moved": geom::webcam_move(area, place, shape, 66, -130),
                "enlarged": geom::webcam_resize(area, place, shape, 300), "shrunk": geom::webcam_resize(area, place, shape, -900)
            })
        }
        "ton-esleme" => json!(hdr::hdr_sdr_chain(
            number(input, "white"),
            number(input, "peak")
        )),
        "bayt" => json!(cmd::limit_bytes(number(input, "mb"))),
        _ => panic!("Bilinmeyen küme {kind}"),
    }
}

fn first_difference(expected: &Value, actual: &Value, path: &str) -> Option<String> {
    match (expected, actual) {
        (Value::Object(a), Value::Object(b)) if a.len() == b.len() => {
            a.iter().find_map(|(key, value)| {
                let field_path = format!("{path}.{key}");
                match b.get(key) {
                    Some(other) => first_difference(value, other, &field_path),
                    None => Some(format!("{field_path} missing in Rust output")),
                }
            })
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a
            .iter()
            .zip(b)
            .enumerate()
            .find_map(|(i, (a, b))| first_difference(a, b, &format!("{path}[{i}]"))),
        (Value::Number(a), Value::Number(b))
            if a.is_f64() != b.is_f64()
                && a.as_f64() == b.as_f64()
                && a.as_f64().is_some_and(|n| n.abs() < (1u64 << 53) as f64) =>
        {
            None
        }
        _ if expected == actual => None,
        _ => Some(format!("{path} C# {expected}, Rust {actual}")),
    }
}

#[test]
fn kaydedici_cevap_anahtari() {
    let mut differences = Vec::new();
    let mut count = 0;
    for (index, line) in include_str!("veri/kaydedici.jsonl").lines().enumerate() {
        let row: Value = serde_json::from_str(line)
            .unwrap_or_else(|error| panic!("Satır {}: {error}", index + 1));
        let actual = outcome(text(&row, "tur"), &row["girdi"]);
        if let Some(diff) = first_difference(&row["sonuc"], &actual, "") {
            differences.push(format!("{} {}: {diff}", index + 1, text(&row, "ad")));
        }
        count += 1;
    }
    assert!(count > 0, "Cevap anahtarı boş");
    assert!(
        differences.is_empty(),
        "{}/{} satır farklı:\n{}",
        differences.len(),
        count,
        differences
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
