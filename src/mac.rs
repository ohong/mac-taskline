use gpui::{Image, ImageFormat};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    sync::Arc,
};

unsafe extern "C" {
    fn sample_mac_len(processes: i32, options: i32, volumes: i32, len: *mut usize) -> *mut u8;
    fn free(p: *mut c_void);
    pub fn getuid() -> u32;
    pub fn signal_task(pid: i32, start: i64, force: i32) -> i32;
    pub fn activate_pid(pid: i32) -> i32;
    pub fn install_menu();
    pub fn show_main_window();
    pub fn hotkey(enable: i32) -> i32;
    pub fn visible() -> i32;
    fn set_reading(index: i32, str: *const c_char);
    fn tailnet_peers(json: *const u8, len: usize) -> *mut c_char;
    fn load_prefs() -> *mut c_char;
    fn store_prefs(prefs: *const c_char);
    pub fn display_options() -> i32;
    pub fn configure_window(system: i32, dark: i32, glass: i32, sidebar: f64);
    fn symbol_png(name: *const c_char, tint: i32, len: *mut usize) -> *mut u8;
    fn icon_png(pid: i32, len: *mut usize) -> *mut u8;
    fn agents() -> *mut c_char;
    fn login_items(target: *const c_char, enable: i32) -> *mut c_char;
}

// Each string returned by the Objective-C bridge is a new strdup allocation.
unsafe fn take(p: *mut c_char) -> String {
    assert!(!p.is_null());
    unsafe {
        let s = CStr::from_ptr(p).to_string_lossy().into_owned();
        free(p.cast());
        s
    }
}
pub fn sample(processes: bool, commands: bool, gpu: bool, volumes: bool) -> String {
    unsafe {
        let mut len = 0;
        let p = sample_mac_len(
            processes as i32,
            commands as i32 + 2 * gpu as i32,
            volumes as i32,
            &mut len,
        );
        assert!(!p.is_null());
        let bytes = std::slice::from_raw_parts(p, len).to_vec();
        free(p.cast());
        String::from_utf8(bytes)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    }
}
pub fn tailnet(json: &[u8]) -> String {
    unsafe { take(tailnet_peers(json.as_ptr(), json.len())) }
}
pub fn readable(fd: i32, timeout: std::time::Duration) -> bool {
    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }
    unsafe extern "C" {
        fn poll(fds: *mut PollFd, count: u32, timeout: i32) -> i32;
    }
    const POLLIN: i16 = 1;
    let mut p = PollFd {
        fd,
        events: POLLIN,
        revents: 0,
    };
    unsafe { poll(&mut p, 1, timeout.as_millis() as i32 + 1) > 0 }
}
pub fn prefs() -> String {
    unsafe { take(load_prefs()) }
}
pub fn save(s: String) {
    unsafe { store_prefs(CString::new(s).unwrap().as_ptr()) }
}
pub fn reading(i: usize, s: String) {
    unsafe { set_reading(i as i32, CString::new(s).unwrap().as_ptr()) }
}
pub fn icon(pid: i32) -> Option<Arc<Image>> {
    png(|len| unsafe { icon_png(pid, len) })
}
pub fn symbol(name: &str, tint: u32) -> Option<Arc<Image>> {
    let name = CString::new(name).unwrap();
    png(|len| unsafe { symbol_png(name.as_ptr(), tint as i32, len) })
}
fn png(render: impl FnOnce(&mut usize) -> *mut u8) -> Option<Arc<Image>> {
    unsafe {
        let mut n = 0;
        let p = render(&mut n);
        if p.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(p, n).to_vec();
        free(p.cast());
        Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
    }
}
pub fn launch_agents() -> String {
    unsafe { take(agents()) }
}
pub fn logins(path: Option<&str>, enable: bool) -> String {
    let s = path.map(|p| CString::new(p).unwrap());
    unsafe {
        take(login_items(
            s.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            enable as i32,
        ))
    }
}

pub fn clock() -> String {
    unsafe extern "C" {
        fn sample_clock() -> *mut c_char;
    }
    unsafe { take(sample_clock()) }
}
