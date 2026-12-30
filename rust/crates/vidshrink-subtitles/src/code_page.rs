#[cfg(not(windows))]
use vidshrink_core::subtitles::charset::ansi_code_page;

#[cfg(windows)]
pub fn system_code_page() -> i32 {
    use windows_sys::Win32::Globalization::{
        GetLocaleInfoEx, LOCALE_IDEFAULTANSICODEPAGE, LOCALE_RETURN_NUMBER,
    };

    let mut page = 0u32;
    // SAFETY: null ad kullanıcının yerelidir; hedef, sayı dönüşünün istediği iki u16'lık yazılabilir alandır.
    let written = unsafe {
        GetLocaleInfoEx(
            std::ptr::null(),
            LOCALE_IDEFAULTANSICODEPAGE | LOCALE_RETURN_NUMBER,
            (&raw mut page).cast(),
            2,
        )
    };
    if written == 0 {
        return 0;
    }
    i32::try_from(page).unwrap_or(0)
}

#[cfg(not(windows))]
pub fn system_code_page() -> i32 {
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty());
    ansi_code_page(&locale.unwrap_or_default())
}
