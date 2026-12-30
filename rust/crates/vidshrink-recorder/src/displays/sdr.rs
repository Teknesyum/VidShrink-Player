use windows::Win32::{
    Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
        DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
        QueryDisplayConfig,
    },
    Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS},
};

pub(super) fn read(name: &str) -> Option<f64> {
    for path in active_paths()? {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: path.sourceInfo.adapterId,
                id: path.sourceInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: İşaretçi tam kaynak paketinin başını gösterir, tür ve boyut doğru doldurulmuştur.
        if unsafe { DisplayConfigGetDeviceInfo((&raw mut source).cast()) } != 0
            || !crate::audio::ordinal_ignore_case(
                &super::device_name(&source.viewGdiDeviceName),
                name,
            )
        {
            continue;
        }

        let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: İşaretçi tam hedef paketinin başını gösterir ve sonuç alanı yazılabilirdir.
        if unsafe { DisplayConfigGetDeviceInfo((&raw mut white).cast()) } != 0
            || white.SDRWhiteLevel == 0
        {
            return None;
        }
        return Some(super::sdr_white_to_nits(white.SDRWhiteLevel));
    }
    None
}

fn active_paths() -> Option<Vec<DISPLAYCONFIG_PATH_INFO>> {
    for _ in 0..3 {
        let (mut path_count, mut mode_count) = (0, 0);
        // SAFETY: Her iki sayaç bu çağrı boyunca geçerli yazılabilir adreslerdir.
        if unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        } != ERROR_SUCCESS
            || path_count == 0
        {
            return None;
        }

        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = reserved(path_count)?;
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = reserved(mode_count.max(1))?;
        // SAFETY: Diziler çağrı sırasında canlıdır ve belirtilen eleman sayıları kadar yazılabilir.
        let status = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if status == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if status != ERROR_SUCCESS {
            return None;
        }
        paths.truncate(path_count as usize);
        return Some(paths);
    }
    None
}

fn reserved<T: Default>(count: u32) -> Option<Vec<T>> {
    let mut items = Vec::new();
    items.try_reserve_exact(count as usize).ok()?;
    items.resize_with(count as usize, T::default);
    Some(items)
}
