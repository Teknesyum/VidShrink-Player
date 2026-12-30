use crate::DdaOutput;

#[derive(Debug, Clone, Copy)]
pub struct DdaMonitor {
    pub monitor_handle: isize,
    pub adapter_index: u32,
    pub output: DdaOutput,
}

pub fn enumerate_dda_outputs() -> Vec<DdaOutput> {
    enumerate_dda_monitors()
        .into_iter()
        .map(|monitor| monitor.output)
        .collect()
}

pub fn enumerate_dda_monitors() -> Vec<DdaMonitor> {
    #[cfg(windows)]
    {
        windows::enumerate()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
mod windows;

pub fn sdr_white_to_nits(raw: u32) -> f64 {
    f64::from(raw) / 1000.0 * 80.0
}

pub fn sdr_white_level(device_name: &str) -> Option<f64> {
    #[cfg(windows)]
    if !device_name.is_empty() {
        return sdr::read(device_name);
    }
    let _ = device_name;
    None
}

#[cfg(windows)]
fn device_name(name: &[u16]) -> String {
    let end = name
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(name.len());
    String::from_utf16_lossy(&name[..end])
}

#[cfg(windows)]
mod sdr;
