//! The calls into libsurvive, a C library.
//!
//! The unsafe code here is sound because of three things. The context pointer comes from
//! libsurvive, is checked for null, and is closed exactly once, in `drop`. Every object pointer is
//! used at once and never kept, so it cannot outlive the context. And the structs below have the
//! same layout as in libsurvive's headers when it is built with its default of 64-bit numbers.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

/// A tracker or a controller, but not a base station or an HMD.
const OBJECT: c_int = 3;

#[repr(C)]
struct SurvivePose {
    position: [f64; 3],
    /// w x y z
    rotation: [f64; 4],
}

#[link(name = "survive")]
unsafe extern "C" {
    fn survive_simple_init(argument_count: c_int, arguments: *const *const c_char) -> *mut c_void;
    fn survive_simple_start_thread(context: *mut c_void);
    fn survive_simple_wait_for_update(context: *mut c_void) -> bool;
    fn survive_simple_get_next_updated(context: *mut c_void) -> *const c_void;
    fn survive_simple_object_get_type(object: *const c_void) -> c_int;
    fn survive_simple_object_get_latest_pose(object: *const c_void, pose: *mut SurvivePose) -> f64;
    fn survive_simple_serial_number(object: *const c_void) -> *const c_char;
    fn survive_simple_object_name(object: *const c_void) -> *const c_char;
    fn survive_simple_close(context: *mut c_void);
}

pub struct Survive {
    context: *mut c_void,
}

pub struct TrackerPose {
    pub serial: String,
    pub position: [f64; 3],
    pub rotation: [f64; 4],
}

impl Survive {
    /// The arguments are libsurvive's own, such as --simulator. None if it would not start.
    pub fn start(arguments: &[String]) -> Option<Survive> {
        let mut texts = Vec::new();
        for argument in arguments {
            texts.push(CString::new(argument.as_str()).ok()?);
        }
        let pointers: Vec<*const c_char> = texts.iter().map(|text| text.as_ptr()).collect();
        let context = unsafe { survive_simple_init(pointers.len() as c_int, pointers.as_ptr()) };
        if context.is_null() {
            return None;
        }
        unsafe { survive_simple_start_thread(context) };
        Some(Survive { context })
    }

    /// Sleeps until something moved. False when libsurvive has stopped.
    pub fn wait_for_news(&mut self) -> bool {
        unsafe { survive_simple_wait_for_update(self.context) }
    }

    /// Call this until it gives None, after every wait.
    pub fn next_moved_tracker(&mut self) -> Option<TrackerPose> {
        loop {
            let object = unsafe { survive_simple_get_next_updated(self.context) };
            if object.is_null() {
                return None;
            }
            if unsafe { survive_simple_object_get_type(object) } != OBJECT {
                continue;
            }
            let mut pose = SurvivePose {
                position: [0.0; 3],
                rotation: [1.0, 0.0, 0.0, 0.0],
            };
            // libsurvive's pretend tracker has no serial number, only a name.
            let (serial, name) = unsafe {
                survive_simple_object_get_latest_pose(object, &mut pose);
                (
                    CStr::from_ptr(survive_simple_serial_number(object)),
                    CStr::from_ptr(survive_simple_object_name(object)),
                )
            };
            let known_as = match serial.is_empty() {
                true => name,
                false => serial,
            };
            return Some(TrackerPose {
                serial: known_as.to_string_lossy().into_owned(),
                position: pose.position,
                rotation: pose.rotation,
            });
        }
    }
}

impl Drop for Survive {
    fn drop(&mut self) {
        unsafe { survive_simple_close(self.context) };
    }
}
