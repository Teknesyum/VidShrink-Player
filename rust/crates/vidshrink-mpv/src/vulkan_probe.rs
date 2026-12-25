use libloading::Library;
use std::ffi::c_void;
use std::sync::OnceLock;

#[repr(C)]
struct VkInstanceCreateInfo {
    s_type: i32,
    p_next: *const c_void,
    flags: u32,
    p_application_info: *const c_void,
    enabled_layer_count: u32,
    pp_enabled_layer_names: *const *const u8,
    enabled_extension_count: u32,
    pp_enabled_extension_names: *const *const u8,
}

type VkCreateInstanceFn =
    unsafe extern "C" fn(*const VkInstanceCreateInfo, *const c_void, *mut *mut c_void) -> i32;
type VkEnumeratePhysicalDevicesFn =
    unsafe extern "C" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
type VkDestroyInstanceFn = unsafe extern "C" fn(*mut c_void, *const c_void);

static HAS_VULKAN_DEVICE: OnceLock<bool> = OnceLock::new();

pub fn has_vulkan_device() -> bool {
    *HAS_VULKAN_DEVICE.get_or_init(probe_vulkan)
}

fn loader_names() -> &'static [&'static str] {
    if cfg!(target_os = "windows") {
        &["vulkan-1.dll"]
    } else if cfg!(target_os = "macos") {
        &["libvulkan.1.dylib", "libMoltenVK.dylib"]
    } else {
        &["libvulkan.so.1", "libvulkan.so"]
    }
}

fn probe_vulkan() -> bool {
    #[cfg(target_os = "windows")]
    let _guard = crate::ffi::ThreadErrorModeGuard::suppress_critical_errors();

    let mut lib: Option<Library> = None;
    for name in loader_names() {
        if let Ok(loaded) = unsafe { Library::new(name) } {
            lib = Some(loaded);
            break;
        }
    }

    let Some(lib) = lib else {
        return cfg!(target_os = "macos");
    };

    unsafe {
        let Ok(create) = lib.get::<VkCreateInstanceFn>(b"vkCreateInstance\0") else {
            return false;
        };
        let Ok(enumerate) =
            lib.get::<VkEnumeratePhysicalDevicesFn>(b"vkEnumeratePhysicalDevices\0")
        else {
            return false;
        };
        let Ok(destroy) = lib.get::<VkDestroyInstanceFn>(b"vkDestroyInstance\0") else {
            return false;
        };

        let info = VkInstanceCreateInfo {
            s_type: 1,
            p_next: std::ptr::null(),
            flags: 0,
            p_application_info: std::ptr::null(),
            enabled_layer_count: 0,
            pp_enabled_layer_names: std::ptr::null(),
            enabled_extension_count: 0,
            pp_enabled_extension_names: std::ptr::null(),
        };
        let mut instance: *mut c_void = std::ptr::null_mut();
        let created = create(&info, std::ptr::null(), &mut instance);
        if created != 0 || instance.is_null() {
            return false;
        }

        let mut count: u32 = 0;
        let listed = enumerate(instance, &mut count, std::ptr::null_mut());
        destroy(instance, std::ptr::null());
        listed >= 0 && count > 0
    }
}
