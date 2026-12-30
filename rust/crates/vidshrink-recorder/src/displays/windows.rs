use windows::Win32::Graphics::Dxgi::{
    Common::{
        DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_MODE_ROTATION_IDENTITY,
        DXGI_MODE_ROTATION_UNSPECIFIED,
    },
    CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput, IDXGIOutput6,
};
use windows_core::Interface;

use super::DdaMonitor;
use crate::{DdaDisplayInfo, DdaOutput};

const MAX_OUTPUTS: i32 = 16;
const DEFAULT_ADAPTER: u32 = 0;

pub(super) fn enumerate() -> Vec<DdaMonitor> {
    // SAFETY: windows bağlaması doğru fabrika arayüzünü ister ve dönen COM referansını sahiplenir.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };
    // SAFETY: Canlı DXGI fabrikası ilk bağdaştırıcıya ait COM referansını döndürür.
    let Ok(adapter) = (unsafe { factory.EnumAdapters(DEFAULT_ADAPTER) }) else {
        return Vec::new();
    };
    let mut monitors = Vec::new();
    for index in 0..MAX_OUTPUTS {
        // SAFETY: Bu çıkış sıra numarası canlı bağdaştırıcıda sorgulanır.
        let Ok(output) = (unsafe { adapter.EnumOutputs(index as u32) }) else {
            break;
        };
        // SAFETY: Çıkış tanımı canlı COM arayüzünden yazılabilir bir değer olarak alınır.
        let Ok(desc) = (unsafe { output.GetDesc() }) else {
            continue;
        };
        if !desc.AttachedToDesktop.as_bool()
            || !matches!(
                desc.Rotation,
                DXGI_MODE_ROTATION_UNSPECIFIED | DXGI_MODE_ROTATION_IDENTITY
            )
        {
            continue;
        }
        let rect = desc.DesktopCoordinates;
        let Some(width) = rect.right.checked_sub(rect.left).filter(|&n| n > 1) else {
            continue;
        };
        let Some(height) = rect.bottom.checked_sub(rect.top).filter(|&n| n > 1) else {
            continue;
        };
        let display = hdr_display(&output);
        monitors.push(DdaMonitor {
            monitor_handle: desc.Monitor.0 as isize,
            adapter_index: DEFAULT_ADAPTER,
            output: DdaOutput {
                index,
                x: rect.left,
                y: rect.top,
                width,
                height,
                hdr: display.is_some(),
                display,
                sdr_white_nits: display
                    .and_then(|_| super::sdr_white_level(&super::device_name(&desc.DeviceName))),
            },
        });
    }
    monitors
}

fn hdr_display(output: &IDXGIOutput) -> Option<DdaDisplayInfo> {
    let output: IDXGIOutput6 = output.cast().ok()?;
    // SAFETY: Arayüz QueryInterface ile doğrulandı ve COM referansı tanım çağrısı boyunca canlıdır.
    let desc = unsafe { output.GetDesc1() }.ok()?;
    (desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020).then(|| DdaDisplayInfo {
        red_x: f64::from(desc.RedPrimary[0]),
        red_y: f64::from(desc.RedPrimary[1]),
        green_x: f64::from(desc.GreenPrimary[0]),
        green_y: f64::from(desc.GreenPrimary[1]),
        blue_x: f64::from(desc.BluePrimary[0]),
        blue_y: f64::from(desc.BluePrimary[1]),
        white_x: f64::from(desc.WhitePoint[0]),
        white_y: f64::from(desc.WhitePoint[1]),
        min_nits: f64::from(desc.MinLuminance),
        max_nits: f64::from(desc.MaxLuminance),
        max_full_frame_nits: f64::from(desc.MaxFullFrameLuminance),
    })
}
