//! Every pointer here comes from the OpenXR loader or the game. OpenXR promises that each one is
//! either null or points at a valid value of its type, so each is checked for null and then used.

use crate::runtime::{
    API_VERSION, EYE_COUNT, EYE_HEIGHT, EYE_WIDTH, RUNTIME_NAME, RUNTIME_VERSION, Runtime,
    VULKAN_EXTENSION,
};
use crate::text::copy_into;
use crate::unsupported::{Stub, stub_for};
use openxr_sys as xr;
use openxr_sys::Handle;
use openxr_sys::pfn::VoidFunction;
use openxr_sys::platform::{VkInstance, VkPhysicalDevice};
use std::ffi::{CStr, c_char};
use std::sync::{LazyLock, Mutex, MutexGuard};
use yume_ipc::default_socket_path;

const LOADER_INTERFACE_VERSION: u32 = 1;
const VULKAN_SUCCESS: i32 = 0;
const VULKAN_INCOMPLETE: i32 = 5;
const NO_VULKAN_EXTENSIONS: [c_char; 1] = [0];

static RUNTIME: LazyLock<Mutex<Runtime>> =
    LazyLock::new(|| Mutex::new(Runtime::new(default_socket_path())));

#[link(name = "vulkan")]
unsafe extern "system" {
    fn vkEnumeratePhysicalDevices(
        instance: VkInstance,
        count: *mut u32,
        devices: *mut VkPhysicalDevice,
    ) -> i32;
}

fn runtime() -> MutexGuard<'static, Runtime> {
    match RUNTIME.lock() {
        Ok(runtime) => runtime,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn result_of(outcome: Result<(), xr::Result>) -> xr::Result {
    match outcome {
        Ok(()) => xr::Result::SUCCESS,
        Err(error) => error,
    }
}

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
unsafe extern "system" fn xrNegotiateLoaderRuntimeInterface(
    loader_info: *const xr::NegotiateLoaderInfo,
    runtime_request: *mut xr::NegotiateRuntimeRequest,
) -> xr::Result {
    let Some(loader_info) = (unsafe { loader_info.as_ref() }) else {
        return xr::Result::ERROR_INITIALIZATION_FAILED;
    };
    let Some(runtime_request) = (unsafe { runtime_request.as_mut() }) else {
        return xr::Result::ERROR_INITIALIZATION_FAILED;
    };
    if !loader_speaks_our_version(loader_info) || !is_a_runtime_request(runtime_request) {
        return xr::Result::ERROR_INITIALIZATION_FAILED;
    }
    runtime_request.runtime_interface_version = LOADER_INTERFACE_VERSION;
    runtime_request.runtime_api_version = API_VERSION;
    runtime_request.get_instance_proc_addr = Some(get_instance_proc_addr);
    xr::Result::SUCCESS
}

fn loader_speaks_our_version(loader_info: &xr::NegotiateLoaderInfo) -> bool {
    loader_info.struct_type == xr::LoaderInterfaceStructs::LOADER_INFO
        && loader_info.struct_version as usize == xr::LOADER_INFO_STRUCT_VERSION
        && loader_info.struct_size == size_of::<xr::NegotiateLoaderInfo>()
        && loader_info.min_interface_version <= LOADER_INTERFACE_VERSION
        && loader_info.max_interface_version >= LOADER_INTERFACE_VERSION
        && loader_info.min_api_version <= API_VERSION
        && loader_info.max_api_version >= API_VERSION
}

fn is_a_runtime_request(runtime_request: &xr::NegotiateRuntimeRequest) -> bool {
    runtime_request.struct_type == xr::LoaderInterfaceStructs::RUNTIME_REQUEST
        && runtime_request.struct_version as usize == xr::RUNTIME_INFO_STRUCT_VERSION
        && runtime_request.struct_size == size_of::<xr::NegotiateRuntimeRequest>()
}

unsafe extern "system" fn get_instance_proc_addr(
    instance: xr::Instance,
    name: *const c_char,
    function: *mut Option<VoidFunction>,
) -> xr::Result {
    let Some(function) = (unsafe { function.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    *function = None;
    if name.is_null() {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return xr::Result::ERROR_FUNCTION_UNSUPPORTED;
    };
    if !works_without_an_instance(name)
        && let Err(error) = runtime().check_instance(instance.into_raw())
    {
        return error;
    }
    if let Some(address) = built_function(name) {
        *function = Some(unsafe { std::mem::transmute::<*const (), VoidFunction>(address) });
        return xr::Result::SUCCESS;
    }
    if let Some(stub) = stub_for(name) {
        *function = Some(unsafe { std::mem::transmute::<Stub, VoidFunction>(stub) });
        return xr::Result::SUCCESS;
    }
    xr::Result::ERROR_FUNCTION_UNSUPPORTED
}

fn works_without_an_instance(name: &str) -> bool {
    name == "xrEnumerateInstanceExtensionProperties" || name == "xrCreateInstance"
}

fn built_function(name: &str) -> Option<*const ()> {
    let address = match name {
        "xrGetInstanceProcAddr" => get_instance_proc_addr as *const (),
        "xrEnumerateInstanceExtensionProperties" => {
            enumerate_instance_extension_properties as *const ()
        }
        "xrCreateInstance" => create_instance as *const (),
        "xrDestroyInstance" => destroy_instance as *const (),
        "xrGetInstanceProperties" => get_instance_properties as *const (),
        "xrGetSystem" => get_system as *const (),
        "xrEnumerateViewConfigurations" => enumerate_view_configurations as *const (),
        "xrGetViewConfigurationProperties" => get_view_configuration_properties as *const (),
        "xrEnumerateViewConfigurationViews" => enumerate_view_configuration_views as *const (),
        "xrEnumerateEnvironmentBlendModes" => enumerate_environment_blend_modes as *const (),
        "xrGetVulkanGraphicsRequirementsKHR" => get_vulkan_graphics_requirements as *const (),
        "xrGetVulkanInstanceExtensionsKHR" => get_vulkan_extensions as *const (),
        "xrGetVulkanDeviceExtensionsKHR" => get_vulkan_extensions as *const (),
        "xrGetVulkanGraphicsDeviceKHR" => get_vulkan_graphics_device as *const (),
        "xrCreateSession" => create_session as *const (),
        "xrDestroySession" => destroy_session as *const (),
        _ => return None,
    };
    Some(address)
}

unsafe fn output_slice<'a, T>(
    length: usize,
    capacity: u32,
    count_output: *mut u32,
    output: *mut T,
) -> Result<Option<&'a mut [T]>, xr::Result> {
    let Some(count_output) = (unsafe { count_output.as_mut() }) else {
        return Err(xr::Result::ERROR_VALIDATION_FAILURE);
    };
    *count_output = length as u32;
    if capacity == 0 {
        return Ok(None);
    }
    if (capacity as usize) < length {
        return Err(xr::Result::ERROR_SIZE_INSUFFICIENT);
    }
    if output.is_null() {
        return Err(xr::Result::ERROR_VALIDATION_FAILURE);
    }
    Ok(Some(unsafe {
        std::slice::from_raw_parts_mut(output, length)
    }))
}

unsafe fn write_list<T: Copy>(
    items: &[T],
    capacity: u32,
    count_output: *mut u32,
    output: *mut T,
) -> xr::Result {
    match unsafe { output_slice(items.len(), capacity, count_output, output) } {
        Ok(Some(output)) => {
            output.copy_from_slice(items);
            xr::Result::SUCCESS
        }
        Ok(None) => xr::Result::SUCCESS,
        Err(error) => error,
    }
}

unsafe extern "system" fn enumerate_instance_extension_properties(
    _layer_name: *const c_char,
    capacity: u32,
    count_output: *mut u32,
    properties: *mut xr::ExtensionProperties,
) -> xr::Result {
    let properties = match unsafe { output_slice(1, capacity, count_output, properties) } {
        Ok(Some(properties)) => properties,
        Ok(None) => return xr::Result::SUCCESS,
        Err(error) => return error,
    };
    copy_into(&mut properties[0].extension_name, VULKAN_EXTENSION);
    properties[0].extension_version = xr::KHR_vulkan_enable_SPEC_VERSION;
    xr::Result::SUCCESS
}

unsafe extern "system" fn create_instance(
    create_info: *const xr::InstanceCreateInfo,
    instance: *mut xr::Instance,
) -> xr::Result {
    let Some(create_info) = (unsafe { create_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(instance) = (unsafe { instance.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if create_info.ty != xr::StructureType::INSTANCE_CREATE_INFO {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let extensions = unsafe {
        read_names(
            create_info.enabled_extension_names,
            create_info.enabled_extension_count,
        )
    };
    let api_version = create_info.application_info.api_version;
    match runtime().create_instance(api_version, &extensions) {
        Ok(handle) => {
            *instance = xr::Instance::from_raw(handle);
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe fn read_names(names: *const *const c_char, count: u32) -> Vec<String> {
    if names.is_null() {
        return Vec::new();
    }
    let names = unsafe { std::slice::from_raw_parts(names, count as usize) };
    let mut texts = Vec::new();
    for name in names {
        if !name.is_null() {
            let text = unsafe { CStr::from_ptr(*name) };
            texts.push(text.to_string_lossy().into_owned());
        }
    }
    texts
}

unsafe extern "system" fn destroy_instance(instance: xr::Instance) -> xr::Result {
    result_of(runtime().destroy_instance(instance.into_raw()))
}

unsafe extern "system" fn get_instance_properties(
    instance: xr::Instance,
    properties: *mut xr::InstanceProperties,
) -> xr::Result {
    let Some(properties) = (unsafe { properties.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if let Err(error) = runtime().check_instance(instance.into_raw()) {
        return error;
    }
    properties.runtime_version = RUNTIME_VERSION;
    copy_into(&mut properties.runtime_name, RUNTIME_NAME);
    xr::Result::SUCCESS
}

unsafe extern "system" fn get_system(
    instance: xr::Instance,
    get_info: *const xr::SystemGetInfo,
    system_id: *mut xr::SystemId,
) -> xr::Result {
    let Some(get_info) = (unsafe { get_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(system_id) = (unsafe { system_id.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    match runtime().get_system(instance.into_raw(), get_info.form_factor) {
        Ok(system) => {
            *system_id = xr::SystemId::from_raw(system);
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe extern "system" fn enumerate_view_configurations(
    instance: xr::Instance,
    system_id: xr::SystemId,
    capacity: u32,
    count_output: *mut u32,
    view_configurations: *mut xr::ViewConfigurationType,
) -> xr::Result {
    if let Err(error) = runtime().check_system(instance.into_raw(), system_id.into_raw()) {
        return error;
    }
    let stereo = [xr::ViewConfigurationType::PRIMARY_STEREO];
    unsafe { write_list(&stereo, capacity, count_output, view_configurations) }
}

unsafe extern "system" fn get_view_configuration_properties(
    instance: xr::Instance,
    system_id: xr::SystemId,
    view_configuration: xr::ViewConfigurationType,
    properties: *mut xr::ViewConfigurationProperties,
) -> xr::Result {
    let Some(properties) = (unsafe { properties.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if let Err(error) = check_stereo(instance, system_id, view_configuration) {
        return error;
    }
    properties.view_configuration_type = view_configuration;
    properties.fov_mutable = xr::FALSE;
    xr::Result::SUCCESS
}

fn check_stereo(
    instance: xr::Instance,
    system_id: xr::SystemId,
    view_configuration: xr::ViewConfigurationType,
) -> Result<(), xr::Result> {
    runtime().check_system(instance.into_raw(), system_id.into_raw())?;
    if view_configuration != xr::ViewConfigurationType::PRIMARY_STEREO {
        return Err(xr::Result::ERROR_VIEW_CONFIGURATION_TYPE_UNSUPPORTED);
    }
    Ok(())
}

unsafe extern "system" fn enumerate_view_configuration_views(
    instance: xr::Instance,
    system_id: xr::SystemId,
    view_configuration: xr::ViewConfigurationType,
    capacity: u32,
    count_output: *mut u32,
    views: *mut xr::ViewConfigurationView,
) -> xr::Result {
    if let Err(error) = check_stereo(instance, system_id, view_configuration) {
        return error;
    }
    let views = match unsafe { output_slice(EYE_COUNT, capacity, count_output, views) } {
        Ok(Some(views)) => views,
        Ok(None) => return xr::Result::SUCCESS,
        Err(error) => return error,
    };
    for view in views {
        view.recommended_image_rect_width = EYE_WIDTH;
        view.max_image_rect_width = EYE_WIDTH;
        view.recommended_image_rect_height = EYE_HEIGHT;
        view.max_image_rect_height = EYE_HEIGHT;
        view.recommended_swapchain_sample_count = 1;
        view.max_swapchain_sample_count = 1;
    }
    xr::Result::SUCCESS
}

unsafe extern "system" fn enumerate_environment_blend_modes(
    instance: xr::Instance,
    system_id: xr::SystemId,
    view_configuration: xr::ViewConfigurationType,
    capacity: u32,
    count_output: *mut u32,
    blend_modes: *mut xr::EnvironmentBlendMode,
) -> xr::Result {
    if let Err(error) = check_stereo(instance, system_id, view_configuration) {
        return error;
    }
    let opaque = [xr::EnvironmentBlendMode::OPAQUE];
    unsafe { write_list(&opaque, capacity, count_output, blend_modes) }
}

unsafe extern "system" fn get_vulkan_graphics_requirements(
    instance: xr::Instance,
    system_id: xr::SystemId,
    requirements: *mut xr::GraphicsRequirementsVulkanKHR,
) -> xr::Result {
    let Some(requirements) = (unsafe { requirements.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if let Err(error) = runtime().check_system(instance.into_raw(), system_id.into_raw()) {
        return error;
    }
    requirements.min_api_version_supported = xr::Version::new(1, 0, 0);
    requirements.max_api_version_supported = xr::Version::new(1, 3, 0);
    xr::Result::SUCCESS
}

unsafe extern "system" fn get_vulkan_extensions(
    instance: xr::Instance,
    system_id: xr::SystemId,
    capacity: u32,
    count_output: *mut u32,
    buffer: *mut c_char,
) -> xr::Result {
    if let Err(error) = runtime().check_system(instance.into_raw(), system_id.into_raw()) {
        return error;
    }
    unsafe { write_list(&NO_VULKAN_EXTENSIONS, capacity, count_output, buffer) }
}

unsafe extern "system" fn get_vulkan_graphics_device(
    instance: xr::Instance,
    system_id: xr::SystemId,
    vk_instance: VkInstance,
    vk_physical_device: *mut VkPhysicalDevice,
) -> xr::Result {
    let Some(vk_physical_device) = (unsafe { vk_physical_device.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if vk_instance.is_null() {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    if let Err(error) = runtime().check_system(instance.into_raw(), system_id.into_raw()) {
        return error;
    }
    let mut count = 1;
    let mut first_device: VkPhysicalDevice = std::ptr::null();
    let result = unsafe { vkEnumeratePhysicalDevices(vk_instance, &mut count, &mut first_device) };
    let worked = result == VULKAN_SUCCESS || result == VULKAN_INCOMPLETE;
    if !worked || count == 0 {
        return xr::Result::ERROR_RUNTIME_FAILURE;
    }
    *vk_physical_device = first_device;
    xr::Result::SUCCESS
}

unsafe extern "system" fn create_session(
    instance: xr::Instance,
    create_info: *const xr::SessionCreateInfo,
    session: *mut xr::Session,
) -> xr::Result {
    let Some(create_info) = (unsafe { create_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(session) = (unsafe { session.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let has_vulkan_binding = unsafe {
        chain_has(
            create_info.next.cast(),
            xr::StructureType::GRAPHICS_BINDING_VULKAN_KHR,
        )
    };
    let system = create_info.system_id.into_raw();
    match runtime().create_session(instance.into_raw(), system, has_vulkan_binding) {
        Ok(handle) => {
            *session = xr::Session::from_raw(handle);
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe fn chain_has(mut next: *const xr::BaseInStructure, wanted: xr::StructureType) -> bool {
    while let Some(structure) = unsafe { next.as_ref() } {
        if structure.ty == wanted {
            return true;
        }
        next = structure.next;
    }
    false
}

unsafe extern "system" fn destroy_session(session: xr::Session) -> xr::Result {
    result_of(runtime().destroy_session(session.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::ptr::{null, null_mut};

    const NO_SUCH_INSTANCE: u64 = 999_999;

    fn loader_info() -> xr::NegotiateLoaderInfo {
        xr::NegotiateLoaderInfo {
            struct_type: xr::LoaderInterfaceStructs::LOADER_INFO,
            struct_version: 1,
            struct_size: size_of::<xr::NegotiateLoaderInfo>(),
            min_interface_version: 1,
            max_interface_version: 1,
            min_api_version: xr::Version::new(1, 0, 0),
            max_api_version: xr::Version::new(1, 1, 4095),
        }
    }

    fn runtime_request() -> xr::NegotiateRuntimeRequest {
        xr::NegotiateRuntimeRequest {
            struct_type: xr::LoaderInterfaceStructs::RUNTIME_REQUEST,
            struct_version: 1,
            struct_size: size_of::<xr::NegotiateRuntimeRequest>(),
            runtime_interface_version: 0,
            runtime_api_version: xr::Version::new(0, 0, 0),
            get_instance_proc_addr: None,
        }
    }

    fn look_up(instance: u64, name: &str) -> (xr::Result, bool) {
        let name = CString::new(name).unwrap();
        let mut function = None;
        let instance = xr::Instance::from_raw(instance);
        let result = unsafe { get_instance_proc_addr(instance, name.as_ptr(), &mut function) };
        (result, function.is_some())
    }

    #[test]
    fn the_loader_is_told_our_version_and_where_to_look_up_functions() {
        let mut request = runtime_request();

        let result = unsafe { xrNegotiateLoaderRuntimeInterface(&loader_info(), &mut request) };

        assert_eq!(result, xr::Result::SUCCESS);
        assert_eq!(request.runtime_interface_version, 1);
        assert_eq!(request.runtime_api_version, API_VERSION);
        assert!(request.get_instance_proc_addr.is_some());
    }

    #[test]
    fn null_pointers_from_the_loader_are_refused() {
        let mut request = runtime_request();

        let no_info = unsafe { xrNegotiateLoaderRuntimeInterface(null(), &mut request) };
        let no_request = unsafe { xrNegotiateLoaderRuntimeInterface(&loader_info(), null_mut()) };

        assert_eq!(no_info, xr::Result::ERROR_INITIALIZATION_FAILED);
        assert_eq!(no_request, xr::Result::ERROR_INITIALIZATION_FAILED);
    }

    #[test]
    fn a_loader_that_needs_a_newer_interface_is_refused() {
        let mut info = loader_info();
        info.min_interface_version = 2;
        info.max_interface_version = 2;
        let mut request = runtime_request();

        let result = unsafe { xrNegotiateLoaderRuntimeInterface(&info, &mut request) };

        assert_eq!(result, xr::Result::ERROR_INITIALIZATION_FAILED);
        assert!(request.get_instance_proc_addr.is_none());
    }

    #[test]
    fn creating_an_instance_can_be_looked_up_without_an_instance() {
        assert_eq!(look_up(0, "xrCreateInstance"), (xr::Result::SUCCESS, true));
    }

    #[test]
    fn other_functions_need_a_valid_instance() {
        assert_eq!(
            look_up(NO_SUCH_INSTANCE, "xrGetSystem"),
            (xr::Result::ERROR_HANDLE_INVALID, false)
        );
    }

    #[test]
    fn a_null_name_or_output_is_refused() {
        let mut function = None;
        let instance = xr::Instance::from_raw(0);
        let name = CString::new("xrCreateInstance").unwrap();

        let no_name = unsafe { get_instance_proc_addr(instance, null(), &mut function) };
        let no_output = unsafe { get_instance_proc_addr(instance, name.as_ptr(), null_mut()) };

        assert_eq!(no_name, xr::Result::ERROR_VALIDATION_FAILURE);
        assert_eq!(no_output, xr::Result::ERROR_VALIDATION_FAILURE);
    }

    #[test]
    fn a_function_called_with_a_bad_instance_gives_an_error() {
        let mut system_id = xr::SystemId::from_raw(0);
        let get_info = xr::SystemGetInfo {
            ty: xr::StructureType::SYSTEM_GET_INFO,
            next: null(),
            form_factor: xr::FormFactor::HEAD_MOUNTED_DISPLAY,
        };
        let instance = xr::Instance::from_raw(NO_SUCH_INSTANCE);

        let result = unsafe { get_system(instance, &get_info, &mut system_id) };

        assert_eq!(result, xr::Result::ERROR_HANDLE_INVALID);
    }

    #[test]
    fn asking_how_many_extensions_there_are_writes_only_the_count() {
        let mut count = 0;

        let result =
            unsafe { enumerate_instance_extension_properties(null(), 0, &mut count, null_mut()) };

        assert_eq!(result, xr::Result::SUCCESS);
        assert_eq!(count, 1);
    }

    #[test]
    fn the_one_extension_is_the_vulkan_one() {
        let mut count = 0;
        let mut properties = xr::ExtensionProperties {
            ty: xr::StructureType::EXTENSION_PROPERTIES,
            next: null_mut(),
            extension_name: [0; xr::MAX_EXTENSION_NAME_SIZE],
            extension_version: 0,
        };

        let result = unsafe {
            enumerate_instance_extension_properties(null(), 1, &mut count, &mut properties)
        };

        let name = unsafe { CStr::from_ptr(properties.extension_name.as_ptr()) };
        assert_eq!(result, xr::Result::SUCCESS);
        assert_eq!(name.to_str().unwrap(), "XR_KHR_vulkan_enable");
    }

    #[test]
    fn a_list_that_does_not_fit_reports_the_size_needed() {
        let items = [1, 2, 3];
        let mut count = 0;
        let mut output = [0; 2];

        let result = unsafe { write_list(&items, 2, &mut count, output.as_mut_ptr()) };

        assert_eq!(result, xr::Result::ERROR_SIZE_INSUFFICIENT);
        assert_eq!(count, 3);
        assert_eq!(output, [0, 0]);
    }

    #[test]
    fn a_list_that_fits_is_written() {
        let items = [1, 2, 3];
        let mut count = 0;
        let mut output = [0; 4];

        let result = unsafe { write_list(&items, 4, &mut count, output.as_mut_ptr()) };

        assert_eq!(result, xr::Result::SUCCESS);
        assert_eq!(count, 3);
        assert_eq!(output, [1, 2, 3, 0]);
    }

    #[test]
    fn the_session_looks_through_the_whole_chain_for_the_vulkan_device() {
        let vulkan = xr::BaseInStructure {
            ty: xr::StructureType::GRAPHICS_BINDING_VULKAN_KHR,
            next: null(),
        };
        let something_else = xr::BaseInStructure {
            ty: xr::StructureType::SYSTEM_GET_INFO,
            next: &vulkan,
        };
        let wanted = xr::StructureType::GRAPHICS_BINDING_VULKAN_KHR;

        assert!(unsafe { chain_has(&something_else, wanted) });
        assert!(!unsafe { chain_has(&vulkan, xr::StructureType::SYSTEM_GET_INFO) });
        assert!(!unsafe { chain_has(null(), wanted) });
    }
}
