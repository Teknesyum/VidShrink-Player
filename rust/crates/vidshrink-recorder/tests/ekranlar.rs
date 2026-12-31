use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use vidshrink_recorder::{
    CameraMode, HostPlatform, RecorderRegion, RecorderRequest, RecorderScale, RecorderTargetKind,
    arguments::{ValidationKind, validate, validate_messages},
    displays,
    input::Point,
    region::{self, snap},
    schedule,
};

fn input<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

fn result<T: Serialize>(value: T) -> Value {
    serde_json::to_value(value).unwrap()
}

fn point(value: &Value) -> Point {
    let [x, y] = input(value);
    Point { x, y }
}

fn rect(value: &Value) -> RecorderRegion {
    let [x, y, width, height] = input(value);
    RecorderRegion {
        x,
        y,
        width,
        height,
    }
}

fn rects(value: &Value) -> Vec<RecorderRegion> {
    value.as_array().unwrap().iter().map(rect).collect()
}

fn rect_result(r: RecorderRegion) -> [i32; 4] {
    [r.x, r.y, r.width, r.height]
}

fn guide(value: &Value) -> Option<snap::Guide> {
    (!value.is_null()).then(|| snap::Guide {
        vertical: input(&value["vertical"]),
        at: input(&value["at"]),
    })
}

fn snap_result(s: snap::Snap) -> Value {
    json!({"point": [s.point.x, s.point.y], "x": s.x, "y": s.y})
}

#[test]
fn csharp_screen_helpers() {
    let data = include_str!("veri/kaydedici-ekranlar.jsonl");
    let mut count = 0;
    for (i, line) in data.lines().enumerate() {
        let v: Value = serde_json::from_str(line).unwrap();
        let kind = v["kind"].as_str().unwrap();
        let actual = match kind {
            "drag" => result(rect_result(region::drag(
                rect(&v["start"]),
                input(&v["grip"]),
                point(&v["delta"]),
                input(&v["ratio"]),
                rect(&v["bounds"]),
            ))),
            "draw" => result(rect_result(region::from_drag(
                point(&v["start"]),
                point(&v["end"]),
                input(&v["ratio"]),
                rect(&v["bounds"]),
            ))),
            "desktop" => result(rect_result(region::desktop(&rects(&v["screens"])))),
            "handle" => result(rect_result(region::handle_rect(
                rect(&v["region"]),
                input(&v["grip"]),
                input(&v["size"]),
            ))),
            "hit" => result(region::hit(
                point(&v["point"]),
                rect(&v["region"]),
                input(&v["band"]),
                input(&v["handle"]),
            )),
            "toolbar" => {
                let [width, height] = input(&v["bar"]);
                let p = region::toolbar(
                    rect(&v["region"]),
                    RecorderScale { width, height },
                    input(&v["gap"]),
                    rect(&v["bounds"]),
                );
                result([p.x, p.y])
            }
            "screen" => result(rect_result(region::screen_of(
                rect(&v["region"]),
                &rects(&v["screens"]),
                rect(&v["bounds"]),
            ))),
            "shape" => result(
                region::shape(
                    rect(&v["region"]),
                    input(&v["band"]),
                    input(&v["handle"]),
                    rect(&v["panel"]),
                    point(&v["origin"]),
                    input(&v["editable"]),
                )
                .into_iter()
                .map(rect_result)
                .collect::<Vec<_>>(),
            ),
            "targets" => result(
                snap::targets(&rects(&v["screens"]), &rects(&v["windows"]))
                    .into_iter()
                    .map(rect_result)
                    .collect::<Vec<_>>(),
            ),
            "snap_drag" => snap_result(snap::drag(
                rect(&v["start"]),
                input(&v["grip"]),
                point(&v["delta"]),
                &rects(&v["targets"]),
                input(&v["threshold"]),
                input(&v["off"]),
            )),
            "snap_point" => snap_result(snap::point(
                point(&v["point"]),
                &rects(&v["targets"]),
                input(&v["threshold"]),
                input(&v["off"]),
            )),
            "lines" => result(
                snap::lines(
                    rect(&v["region"]),
                    guide(&v["x"]),
                    guide(&v["y"]),
                    input(&v["thickness"]),
                )
                .into_iter()
                .map(rect_result)
                .collect::<Vec<_>>(),
            ),
            "ratio" => result(region::ratio(v["input"].as_str().unwrap_or_default())),
            "schedule" => {
                let (anchor, repeat, now) =
                    (input(&v["anchor"]), input(&v["repeat"]), input(&v["now"]));
                json!({"upcoming": schedule::upcoming(anchor, repeat, now), "latest": schedule::latest(anchor, repeat, now)})
            }
            "first" => result(schedule::first(
                input(&v["now"]),
                input(&v["time"]),
                input(&v["repeat"]),
                input(&v["day"]),
            )),
            "time" => result(schedule::parse_time(
                v["input"].as_str().unwrap_or_default(),
            )),
            "late" => result(schedule::LATE_LIMIT_TICKS),
            "white" => result(displays::sdr_white_to_nits(input(&v["raw"]))),
            _ => panic!("unknown oracle row {kind}"),
        };
        if matches!(kind, "ratio" | "white")
            && let (Some(actual), Some(expected)) = (actual.as_f64(), v["expected"].as_f64())
        {
            assert!(
                (actual - expected).abs() <= f64::EPSILON * expected.abs().max(1.0),
                "line {} ({kind}): {actual} != {expected}",
                i + 1
            );
        } else {
            assert_eq!(actual, v["expected"], "line {} ({kind}): {v}", i + 1);
        }
        count += 1;
    }
    assert!(count > 1500);
}

#[test]
fn validation_types_and_legacy_messages() {
    use ValidationKind::*;
    let request = RecorderRequest {
        platform: HostPlatform::Windows,
        target: RecorderTargetKind::Window,
        fps: 0,
        ..Default::default()
    };
    let errors = validate(&request, "");
    assert_eq!(
        errors.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [OutputRequired, FrameRateNonPositive, WindowTitleRequired]
    );
    assert_eq!(
        errors[2].message(),
        "Window capture on gdigrab needs the window title."
    );
    assert_eq!(
        errors.iter().map(ToString::to_string).collect::<Vec<_>>(),
        validate_messages(&request, "")
    );

    let odd = RecorderRequest {
        scale: Some(RecorderScale {
            width: 1279,
            height: 720,
        }),
        ..request.clone()
    };
    assert!(validate(&odd, "out.mp4").iter().any(|error| {
        error.kind == OddDimensions(vidshrink_recorder::arguments::DimensionTarget::OutputScale)
    }));
    let no_dda = RecorderRequest {
        target: RecorderTargetKind::Screen,
        capture: vidshrink_recorder::RecorderCapture::Ddagrab,
        ..request.clone()
    };
    assert!(validate(&no_dda, "out.mp4").iter().any(|error| {
        error.kind == DdagrabUnavailable(vidshrink_recorder::DdagrabFallback::NoOutputs)
    }));
    let invalid_audio = RecorderRequest {
        target: RecorderTargetKind::AudioOnly,
        ..request
    };
    assert_eq!(
        validate(&invalid_audio, "out.mp4")[0].kind,
        AudioInputRequired
    );
    let mode = CameraMode {
        width: 1280,
        height: 720,
        fps: 29.97,
    };
    assert_eq!(
        mode,
        CameraMode {
            width: 1280,
            height: 720,
            fps: 29.97
        }
    );
    assert_ne!(mode, CameraMode { fps: 30.0, ..mode });
}

#[test]
fn wall_clock_rejects_out_of_range_dates() {
    assert_eq!(
        schedule::first(-1, 0, schedule::Repeat::Once, schedule::Weekday::Monday),
        None
    );
    let last = 3_155_378_975_999_999_999;
    assert_eq!(
        schedule::first(last, 0, schedule::Repeat::Daily, schedule::Weekday::Monday),
        None
    );
    assert_eq!(
        schedule::upcoming(last, schedule::Repeat::Weekly, last),
        None
    );
    assert_eq!(
        schedule::latest(last, schedule::Repeat::Weekly, last),
        Some(last)
    );
}

#[test]
fn native_dda_outputs() {
    let monitors = displays::enumerate_dda_monitors();
    #[cfg(not(windows))]
    assert!(monitors.is_empty());
    #[cfg(windows)]
    {
        if monitors.is_empty() {
            eprintln!("SKIPPED: no attached unrotated DXGI output on the default adapter");
            return;
        }
        use windows::Win32::{
            Foundation::POINT,
            Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint},
        };

        for monitor in &monitors {
            let output = monitor.output;
            assert_eq!(monitor.adapter_index, 0);
            assert!(output.width > 1 && output.height > 1);
            assert_eq!(output.hdr, output.display.is_some());
            assert!(
                output
                    .sdr_white_nits
                    .is_none_or(|nits| output.hdr && nits.is_finite() && nits > 0.0)
            );
            let center = POINT {
                x: output.x + output.width / 2,
                y: output.y + output.height / 2,
            };
            // SAFETY: Win32'e yalnız değer olarak bir masaüstü noktası verilir.
            let from_point = unsafe { MonitorFromPoint(center, MONITOR_DEFAULTTONULL) };
            assert_ne!(monitor.monitor_handle, 0);
            assert_eq!(monitor.monitor_handle, from_point.0 as isize);
        }
        assert!(
            monitors
                .windows(2)
                .all(|pair| pair[0].output.index < pair[1].output.index)
        );
        if monitors
            .iter()
            .all(|monitor| monitor.output.sdr_white_nits.is_none())
        {
            eprintln!("SKIPPED: no HDR endpoint with readable SDR white level");
        }
    }
}
