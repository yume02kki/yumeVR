//! With `XR_KHR_vulkan_enable2` the game hands over its own way to reach Vulkan
//! (`pfnGetInstanceProcAddr`) and its own create info. OpenXR promises both are valid during the
//! call. Only the list of extension names is swapped, for a longer list that lives until the call
//! returns.

use ash::vk;
use ash::vk::Handle;
use openxr_sys::platform::{VkGetInstanceProcAddr, VkInstance};
use std::ffi::{CStr, c_char};

pub const INSTANCE_EXTENSIONS: [&CStr; 2] = [
    c"VK_KHR_get_physical_device_properties2",
    c"VK_KHR_external_memory_capabilities",
];
pub const DEVICE_EXTENSIONS: [&CStr; 4] = [
    c"VK_KHR_external_memory",
    c"VK_KHR_external_memory_fd",
    c"VK_KHR_get_memory_requirements2",
    c"VK_KHR_dedicated_allocation",
];

pub fn as_one_text(names: &[&CStr]) -> String {
    let mut words = Vec::new();
    for name in names {
        words.push(name.to_string_lossy().into_owned());
    }
    words.join(" ")
}

pub unsafe fn create_instance(
    get_function: VkGetInstanceProcAddr,
    info: &vk::InstanceCreateInfo,
    allocator: *const vk::AllocationCallbacks,
) -> Result<vk::Instance, vk::Result> {
    let found = unsafe { get_function(std::ptr::null(), c"vkCreateInstance".as_ptr()) };
    let Some(found) = found else {
        return Err(vk::Result::ERROR_INITIALIZATION_FAILED);
    };
    let create: vk::PFN_vkCreateInstance = unsafe { std::mem::transmute(found) };
    let names = unsafe {
        with_ours(
            info.enabled_extension_count,
            info.pp_enabled_extension_names,
            &INSTANCE_EXTENSIONS,
        )
    };
    let mut info = *info;
    info.enabled_extension_count = names.len() as u32;
    info.pp_enabled_extension_names = names.as_ptr();
    let mut instance = vk::Instance::null();
    let result = unsafe { create(&info, allocator, &mut instance) };
    match result {
        vk::Result::SUCCESS => Ok(instance),
        error => Err(error),
    }
}

pub unsafe fn create_device(
    get_function: VkGetInstanceProcAddr,
    instance: vk::Instance,
    physical_device: vk::PhysicalDevice,
    info: &vk::DeviceCreateInfo,
    allocator: *const vk::AllocationCallbacks,
) -> Result<vk::Device, vk::Result> {
    let instance = instance.as_raw() as VkInstance;
    let found = unsafe { get_function(instance, c"vkCreateDevice".as_ptr()) };
    let Some(found) = found else {
        return Err(vk::Result::ERROR_INITIALIZATION_FAILED);
    };
    let create: vk::PFN_vkCreateDevice = unsafe { std::mem::transmute(found) };
    let names = unsafe {
        with_ours(
            info.enabled_extension_count,
            info.pp_enabled_extension_names,
            &DEVICE_EXTENSIONS,
        )
    };
    let mut info = *info;
    info.enabled_extension_count = names.len() as u32;
    info.pp_enabled_extension_names = names.as_ptr();
    let mut device = vk::Device::null();
    let result = unsafe { create(physical_device, &info, allocator, &mut device) };
    match result {
        vk::Result::SUCCESS => Ok(device),
        error => Err(error),
    }
}

unsafe fn with_ours(
    count: u32,
    theirs: *const *const c_char,
    ours: &[&CStr],
) -> Vec<*const c_char> {
    let mut names = Vec::new();
    if count > 0 && !theirs.is_null() {
        let theirs = unsafe { std::slice::from_raw_parts(theirs, count as usize) };
        names.extend_from_slice(theirs);
    }
    for our_name in ours {
        let mut already_there = false;
        for name in &names {
            if unsafe { CStr::from_ptr(*name) } == *our_name {
                already_there = true;
            }
        }
        if !already_there {
            names.push(our_name.as_ptr());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(names: &[*const c_char]) -> Vec<String> {
        let mut texts = Vec::new();
        for name in names {
            let text = unsafe { CStr::from_ptr(*name) };
            texts.push(text.to_string_lossy().into_owned());
        }
        texts
    }

    #[test]
    fn our_extensions_are_added_after_the_games() {
        let theirs = [c"VK_KHR_surface".as_ptr()];

        let names = unsafe { with_ours(1, theirs.as_ptr(), &INSTANCE_EXTENSIONS) };

        assert_eq!(
            texts(&names),
            [
                "VK_KHR_surface",
                "VK_KHR_get_physical_device_properties2",
                "VK_KHR_external_memory_capabilities"
            ]
        );
    }

    #[test]
    fn an_extension_the_game_already_asked_for_is_not_added_twice() {
        let theirs = [
            c"VK_KHR_external_memory_fd".as_ptr(),
            c"VK_KHR_swapchain".as_ptr(),
        ];

        let names = unsafe { with_ours(2, theirs.as_ptr(), &DEVICE_EXTENSIONS) };

        assert_eq!(names.len(), 5);
        assert_eq!(texts(&names)[0], "VK_KHR_external_memory_fd");
    }

    #[test]
    fn a_game_without_extensions_gets_only_ours() {
        let names = unsafe { with_ours(0, std::ptr::null(), &DEVICE_EXTENSIONS) };

        assert_eq!(names.len(), 4);
    }

    #[test]
    fn the_names_are_joined_with_spaces_for_the_first_vulkan_extension() {
        assert_eq!(
            as_one_text(&INSTANCE_EXTENSIONS),
            "VK_KHR_get_physical_device_properties2 VK_KHR_external_memory_capabilities"
        );
    }
}
