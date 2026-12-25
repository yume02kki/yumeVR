//! Every pointer here comes from the OpenXR loader or the game. OpenXR promises that each one is
//! either null or points at a valid value of its type, so each is checked for null and then used.

use crate::frames::{Begun, FRAME_PERIOD_NANOS};
use crate::graphics::Graphics;
use crate::input::Value;
use crate::log::log;
use crate::names::{result_name, structure_type_name};
use crate::runtime::{
    API_VERSION, EXTENSIONS, EYE_COUNT, EYE_HEIGHT, EYE_WIDTH, MAX_LAYERS, MAX_SWAPCHAIN_HEIGHT,
    MAX_SWAPCHAIN_WIDTH, OLDEST_API_VERSION, REFERENCE_SPACES, REFRESH_RATES, RUNTIME_NAME,
    RUNTIME_VERSION, Runtime, SYSTEM_NAME, Synced,
};
use crate::swapchains::{ExtraLayer, ExtraPlace, FORMATS, LayerView, SwapchainRequest};
use crate::text::{copy_into, read_from};
use crate::vulkan_setup;
use ash::vk;
use ash::vk::Handle as _;
use openxr_sys as xr;
use openxr_sys::Handle;
use openxr_sys::pfn::VoidFunction;
use openxr_sys::platform::{VkDevice, VkInstance, VkPhysicalDevice};
use std::ffi::{CStr, c_char};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use yume_common::{Eye, field_of_view};
use yume_ipc::{LayerAlpha, SeenBy, default_socket_path};

const LOADER_INTERFACE_VERSION: u32 = 1;
const VULKAN_SUCCESS: i32 = 0;
const VULKAN_INCOMPLETE: i32 = 5;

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

static GRAPHICS: Mutex<Option<Graphics>> = Mutex::new(None);

static VULKAN_INSTANCE_WE_MADE: AtomicU64 = AtomicU64::new(0);

static CLOCK_START: LazyLock<Instant> = LazyLock::new(Instant::now);

fn now_nanos() -> i64 {
    let nanos = CLOCK_START.elapsed().as_nanos() as i64;
    nanos.max(1)
}

fn runtime() -> MutexGuard<'static, Runtime> {
    match RUNTIME.lock() {
        Ok(runtime) => runtime,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn graphics() -> MutexGuard<'static, Option<Graphics>> {
    match GRAPHICS.lock() {
        Ok(graphics) => graphics,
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
        && loader_info.max_api_version >= OLDEST_API_VERSION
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
        "xrGetVulkanInstanceExtensionsKHR" => get_vulkan_instance_extensions as *const (),
        "xrGetVulkanDeviceExtensionsKHR" => get_vulkan_device_extensions as *const (),
        "xrGetVulkanGraphicsDeviceKHR" => get_vulkan_graphics_device as *const (),
        "xrGetVulkanGraphicsRequirements2KHR" => get_vulkan_graphics_requirements as *const (),
        "xrCreateVulkanInstanceKHR" => create_vulkan_instance as *const (),
        "xrCreateVulkanDeviceKHR" => create_vulkan_device as *const (),
        "xrGetVulkanGraphicsDevice2KHR" => get_vulkan_graphics_device_2 as *const (),
        "xrEnumerateViveTrackerPathsHTCX" => enumerate_vive_tracker_paths as *const (),
        "xrCreateSession" => create_session as *const (),
        "xrDestroySession" => destroy_session as *const (),
        "xrGetSystemProperties" => get_system_properties as *const (),
        "xrEnumerateSwapchainFormats" => enumerate_swapchain_formats as *const (),
        "xrCreateSwapchain" => create_swapchain as *const (),
        "xrDestroySwapchain" => destroy_swapchain as *const (),
        "xrEnumerateSwapchainImages" => enumerate_swapchain_images as *const (),
        "xrAcquireSwapchainImage" => acquire_swapchain_image as *const (),
        "xrWaitSwapchainImage" => wait_swapchain_image as *const (),
        "xrReleaseSwapchainImage" => release_swapchain_image as *const (),
        "xrLocateSpace" => locate_space as *const (),
        "xrLocateSpaces" => locate_spaces as *const (),
        "xrResultToString" => result_to_string as *const (),
        "xrStructureTypeToString" => structure_type_to_string as *const (),
        "xrGetReferenceSpaceBoundsRect" => get_reference_space_bounds_rect as *const (),
        "xrEnumerateDisplayRefreshRatesFB" => enumerate_refresh_rates as *const (),
        "xrGetDisplayRefreshRateFB" => get_refresh_rate as *const (),
        "xrRequestDisplayRefreshRateFB" => request_refresh_rate as *const (),
        "xrLocateViews" => locate_views as *const (),
        "xrPollEvent" => poll_event as *const (),
        "xrBeginSession" => begin_session as *const (),
        "xrEndSession" => end_session as *const (),
        "xrRequestExitSession" => request_exit_session as *const (),
        "xrWaitFrame" => wait_frame as *const (),
        "xrBeginFrame" => begin_frame as *const (),
        "xrEndFrame" => end_frame as *const (),
        "xrEnumerateReferenceSpaces" => enumerate_reference_spaces as *const (),
        "xrCreateReferenceSpace" => create_reference_space as *const (),
        "xrCreateActionSpace" => create_action_space as *const (),
        "xrDestroySpace" => destroy_space as *const (),
        "xrStringToPath" => string_to_path as *const (),
        "xrPathToString" => path_to_string as *const (),
        "xrCreateActionSet" => create_action_set as *const (),
        "xrDestroyActionSet" => destroy_action_set as *const (),
        "xrCreateAction" => create_action as *const (),
        "xrDestroyAction" => destroy_action as *const (),
        "xrSuggestInteractionProfileBindings" => suggest_bindings as *const (),
        "xrAttachSessionActionSets" => attach_action_sets as *const (),
        "xrSyncActions" => sync_actions as *const (),
        "xrGetActionStateBoolean" => get_action_state_boolean as *const (),
        "xrGetActionStateFloat" => get_action_state_float as *const (),
        "xrGetActionStateVector2f" => get_action_state_vector2f as *const (),
        "xrGetActionStatePose" => get_action_state_pose as *const (),
        "xrGetCurrentInteractionProfile" => get_current_interaction_profile as *const (),
        "xrEnumerateBoundSourcesForAction" => enumerate_bound_sources as *const (),
        "xrGetInputSourceLocalizedName" => get_input_source_name as *const (),
        "xrApplyHapticFeedback" => apply_haptic_feedback as *const (),
        "xrStopHapticFeedback" => stop_haptic_feedback as *const (),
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
    let offered = EXTENSIONS.len();
    let properties = match unsafe { output_slice(offered, capacity, count_output, properties) } {
        Ok(Some(properties)) => properties,
        Ok(None) => return xr::Result::SUCCESS,
        Err(error) => return error,
    };
    for (property, (name, version)) in properties.iter_mut().zip(EXTENSIONS) {
        copy_into(&mut property.extension_name, name);
        property.extension_version = version;
    }
    xr::Result::SUCCESS
}

unsafe extern "system" fn result_to_string(
    instance: xr::Instance,
    value: xr::Result,
    buffer: *mut c_char,
) -> xr::Result {
    unsafe { write_name(instance, &result_name(value), buffer) }
}

unsafe extern "system" fn structure_type_to_string(
    instance: xr::Instance,
    value: xr::StructureType,
    buffer: *mut c_char,
) -> xr::Result {
    unsafe { write_name(instance, &structure_type_name(value), buffer) }
}

unsafe fn write_name(instance: xr::Instance, name: &str, buffer: *mut c_char) -> xr::Result {
    if let Err(error) = runtime().check_instance(instance.into_raw()) {
        return error;
    }
    if buffer.is_null() {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let buffer = unsafe { std::slice::from_raw_parts_mut(buffer, xr::MAX_RESULT_STRING_SIZE) };
    copy_into(buffer, name);
    xr::Result::SUCCESS
}

unsafe extern "system" fn get_reference_space_bounds_rect(
    session: xr::Session,
    kind: xr::ReferenceSpaceType,
    bounds: *mut xr::Extent2Df,
) -> xr::Result {
    let Some(bounds) = (unsafe { bounds.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let nothing = xr::Extent2Df {
        width: 0.0,
        height: 0.0,
    };
    match runtime().play_area_size(session.into_raw(), kind) {
        Ok(Some(size)) => {
            *bounds = size;
            xr::Result::SUCCESS
        }
        Ok(None) => {
            *bounds = nothing;
            xr::Result::SPACE_BOUNDS_UNAVAILABLE
        }
        Err(error) => error,
    }
}

unsafe extern "system" fn enumerate_refresh_rates(
    session: xr::Session,
    capacity: u32,
    count_output: *mut u32,
    rates: *mut f32,
) -> xr::Result {
    if let Err(error) = runtime().check_session(session.into_raw()) {
        return error;
    }
    unsafe { write_list(&REFRESH_RATES, capacity, count_output, rates) }
}

unsafe extern "system" fn get_refresh_rate(session: xr::Session, rate: *mut f32) -> xr::Result {
    let Some(rate) = (unsafe { rate.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if let Err(error) = runtime().check_session(session.into_raw()) {
        return error;
    }
    *rate = REFRESH_RATES[0];
    xr::Result::SUCCESS
}

unsafe extern "system" fn request_refresh_rate(session: xr::Session, rate: f32) -> xr::Result {
    result_of(runtime().request_refresh_rate(session.into_raw(), rate))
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
    let destroyed = runtime().destroy_instance(instance.into_raw());
    if destroyed.is_ok() {
        *graphics() = None;
    }
    result_of(destroyed)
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

unsafe fn write_text(
    text: &str,
    capacity: u32,
    count_output: *mut u32,
    buffer: *mut c_char,
) -> xr::Result {
    let mut characters = Vec::new();
    for byte in text.bytes() {
        characters.push(byte as c_char);
    }
    characters.push(0);
    unsafe { write_list(&characters, capacity, count_output, buffer) }
}

unsafe extern "system" fn get_vulkan_instance_extensions(
    instance: xr::Instance,
    system_id: xr::SystemId,
    capacity: u32,
    count_output: *mut u32,
    buffer: *mut c_char,
) -> xr::Result {
    if let Err(error) = runtime().check_system(instance.into_raw(), system_id.into_raw()) {
        return error;
    }
    let names = vulkan_setup::as_one_text(&vulkan_setup::INSTANCE_EXTENSIONS);
    unsafe { write_text(&names, capacity, count_output, buffer) }
}

unsafe extern "system" fn get_vulkan_device_extensions(
    instance: xr::Instance,
    system_id: xr::SystemId,
    capacity: u32,
    count_output: *mut u32,
    buffer: *mut c_char,
) -> xr::Result {
    if let Err(error) = runtime().check_system(instance.into_raw(), system_id.into_raw()) {
        return error;
    }
    let names = vulkan_setup::as_one_text(&vulkan_setup::DEVICE_EXTENSIONS);
    unsafe { write_text(&names, capacity, count_output, buffer) }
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
    match unsafe { first_physical_device(vk_instance) } {
        Some(first_device) => {
            *vk_physical_device = first_device;
            xr::Result::SUCCESS
        }
        None => xr::Result::ERROR_RUNTIME_FAILURE,
    }
}

unsafe fn first_physical_device(vk_instance: VkInstance) -> Option<VkPhysicalDevice> {
    let mut count = 1;
    let mut first_device: VkPhysicalDevice = std::ptr::null();
    let result = unsafe { vkEnumeratePhysicalDevices(vk_instance, &mut count, &mut first_device) };
    let worked = result == VULKAN_SUCCESS || result == VULKAN_INCOMPLETE;
    if !worked || count == 0 {
        return None;
    }
    Some(first_device)
}

unsafe extern "system" fn get_vulkan_graphics_device_2(
    instance: xr::Instance,
    get_info: *const xr::VulkanGraphicsDeviceGetInfoKHR,
    vk_physical_device: *mut VkPhysicalDevice,
) -> xr::Result {
    let Some(get_info) = (unsafe { get_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let system_id = get_info.system_id;
    let vk_instance = get_info.vulkan_instance;
    unsafe { get_vulkan_graphics_device(instance, system_id, vk_instance, vk_physical_device) }
}

unsafe extern "system" fn create_vulkan_instance(
    instance: xr::Instance,
    create_info: *const xr::VulkanInstanceCreateInfoKHR,
    vulkan_instance: *mut VkInstance,
    vulkan_result: *mut i32,
) -> xr::Result {
    let Some(create_info) = (unsafe { create_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let vulkan_info = create_info
        .vulkan_create_info
        .cast::<vk::InstanceCreateInfo>();
    let (Some(get_function), Some(vulkan_info), Some(vulkan_instance), Some(vulkan_result)) = (
        create_info.pfn_get_instance_proc_addr,
        unsafe { vulkan_info.as_ref() },
        unsafe { vulkan_instance.as_mut() },
        unsafe { vulkan_result.as_mut() },
    ) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let system = create_info.system_id.into_raw();
    if let Err(error) = runtime().check_system(instance.into_raw(), system) {
        return error;
    }
    let allocator = create_info.vulkan_allocator.cast();
    match unsafe { vulkan_setup::create_instance(get_function, vulkan_info, allocator) } {
        Ok(made) => {
            VULKAN_INSTANCE_WE_MADE.store(made.as_raw(), Ordering::Relaxed);
            *vulkan_instance = made.as_raw() as VkInstance;
            *vulkan_result = VULKAN_SUCCESS;
        }
        Err(error) => {
            log(&format!(
                "Vulkan could not make the game's instance: {error:?}"
            ));
            *vulkan_result = error.as_raw();
        }
    }
    xr::Result::SUCCESS
}

unsafe extern "system" fn create_vulkan_device(
    instance: xr::Instance,
    create_info: *const xr::VulkanDeviceCreateInfoKHR,
    vulkan_device: *mut VkDevice,
    vulkan_result: *mut i32,
) -> xr::Result {
    let Some(create_info) = (unsafe { create_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let vulkan_info = create_info
        .vulkan_create_info
        .cast::<vk::DeviceCreateInfo>();
    let (Some(get_function), Some(vulkan_info), Some(vulkan_device), Some(vulkan_result)) = (
        create_info.pfn_get_instance_proc_addr,
        unsafe { vulkan_info.as_ref() },
        unsafe { vulkan_device.as_mut() },
        unsafe { vulkan_result.as_mut() },
    ) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let system = create_info.system_id.into_raw();
    if let Err(error) = runtime().check_system(instance.into_raw(), system) {
        return error;
    }
    let vulkan_instance = vk::Instance::from_raw(VULKAN_INSTANCE_WE_MADE.load(Ordering::Relaxed));
    let physical_device = vk::PhysicalDevice::from_raw(create_info.vulkan_physical_device as u64);
    let allocator = create_info.vulkan_allocator.cast();
    let made = unsafe {
        vulkan_setup::create_device(
            get_function,
            vulkan_instance,
            physical_device,
            vulkan_info,
            allocator,
        )
    };
    match made {
        Ok(made) => {
            *vulkan_device = made.as_raw() as VkDevice;
            *vulkan_result = VULKAN_SUCCESS;
        }
        Err(error) => {
            log(&format!(
                "Vulkan could not make the game's device: {error:?}"
            ));
            *vulkan_result = error.as_raw();
        }
    }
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
    let wanted = xr::StructureType::GRAPHICS_BINDING_VULKAN_KHR;
    let binding = unsafe { find_in_chain(create_info.next.cast(), wanted) };
    let binding = binding.cast::<xr::GraphicsBindingVulkanKHR>();
    let binding = unsafe { binding.as_ref() };
    let system = create_info.system_id.into_raw();
    let created = runtime().create_session(instance.into_raw(), system, binding.is_some());
    let handle = match created {
        Ok(handle) => handle,
        Err(error) => return error,
    };
    let made = match binding {
        Some(binding) => Graphics::from_binding(binding),
        None => return xr::Result::ERROR_GRAPHICS_DEVICE_INVALID,
    };
    match made {
        Ok(made) => *graphics() = Some(made),
        Err(error) => {
            log(&format!(
                "the game's Vulkan device cannot be used: {error:?}"
            ));
            let _ = runtime().destroy_session(handle);
            return xr::Result::ERROR_GRAPHICS_DEVICE_INVALID;
        }
    }
    *session = xr::Session::from_raw(handle);
    xr::Result::SUCCESS
}

unsafe fn find_in_chain(
    mut next: *const xr::BaseInStructure,
    wanted: xr::StructureType,
) -> *const xr::BaseInStructure {
    while let Some(structure) = unsafe { next.as_ref() } {
        if structure.ty == wanted {
            return next;
        }
        next = structure.next;
    }
    std::ptr::null()
}

unsafe extern "system" fn destroy_session(session: xr::Session) -> xr::Result {
    let destroyed = runtime().destroy_session(session.into_raw());
    if destroyed.is_ok() {
        *graphics() = None;
    }
    result_of(destroyed)
}

unsafe extern "system" fn get_system_properties(
    instance: xr::Instance,
    system_id: xr::SystemId,
    properties: *mut xr::SystemProperties,
) -> xr::Result {
    let Some(properties) = (unsafe { properties.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if let Err(error) = runtime().check_system(instance.into_raw(), system_id.into_raw()) {
        return error;
    }
    properties.system_id = system_id;
    properties.vendor_id = 0;
    copy_into(&mut properties.system_name, SYSTEM_NAME);
    properties.graphics_properties = xr::SystemGraphicsProperties {
        max_swapchain_image_height: MAX_SWAPCHAIN_HEIGHT,
        max_swapchain_image_width: MAX_SWAPCHAIN_WIDTH,
        max_layer_count: MAX_LAYERS,
    };
    properties.tracking_properties = xr::SystemTrackingProperties {
        orientation_tracking: xr::TRUE,
        position_tracking: xr::TRUE,
    };
    xr::Result::SUCCESS
}

unsafe extern "system" fn enumerate_reference_spaces(
    session: xr::Session,
    capacity: u32,
    count_output: *mut u32,
    spaces: *mut xr::ReferenceSpaceType,
) -> xr::Result {
    if let Err(error) = runtime().check_session(session.into_raw()) {
        return error;
    }
    unsafe { write_list(&REFERENCE_SPACES, capacity, count_output, spaces) }
}

unsafe extern "system" fn create_reference_space(
    session: xr::Session,
    create_info: *const xr::ReferenceSpaceCreateInfo,
    space: *mut xr::Space,
) -> xr::Result {
    let Some(create_info) = (unsafe { create_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(space) = (unsafe { space.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let kind = create_info.reference_space_type;
    let offset = create_info.pose_in_reference_space;
    match runtime().create_reference_space(session.into_raw(), kind, offset) {
        Ok(handle) => {
            *space = xr::Space::from_raw(handle);
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe extern "system" fn create_action_space(
    session: xr::Session,
    create_info: *const xr::ActionSpaceCreateInfo,
    space: *mut xr::Space,
) -> xr::Result {
    let Some(create_info) = (unsafe { create_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(space) = (unsafe { space.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let action = create_info.action.into_raw();
    let hand = create_info.subaction_path.into_raw();
    let offset = create_info.pose_in_action_space;
    match runtime().create_action_space(session.into_raw(), action, hand, offset) {
        Ok(handle) => {
            *space = xr::Space::from_raw(handle);
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe extern "system" fn destroy_space(space: xr::Space) -> xr::Result {
    result_of(runtime().destroy_space(space.into_raw()))
}

unsafe extern "system" fn string_to_path(
    instance: xr::Instance,
    path_string: *const c_char,
    path: *mut xr::Path,
) -> xr::Result {
    let Some(path) = (unsafe { path.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if path_string.is_null() {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let Ok(text) = unsafe { CStr::from_ptr(path_string) }.to_str() else {
        return xr::Result::ERROR_PATH_FORMAT_INVALID;
    };
    match runtime().string_to_path(instance.into_raw(), text) {
        Ok(number) => {
            *path = xr::Path::from_raw(number);
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe extern "system" fn path_to_string(
    instance: xr::Instance,
    path: xr::Path,
    capacity: u32,
    count_output: *mut u32,
    buffer: *mut c_char,
) -> xr::Result {
    let text = match runtime().path_to_string(instance.into_raw(), path.into_raw()) {
        Ok(text) => text,
        Err(error) => return error,
    };
    unsafe { write_text(&text, capacity, count_output, buffer) }
}

unsafe extern "system" fn create_action_set(
    instance: xr::Instance,
    create_info: *const xr::ActionSetCreateInfo,
    action_set: *mut xr::ActionSet,
) -> xr::Result {
    let Some(create_info) = (unsafe { create_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(action_set) = (unsafe { action_set.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let name = read_from(&create_info.action_set_name);
    match runtime().create_action_set(instance.into_raw(), &name) {
        Ok(handle) => {
            *action_set = xr::ActionSet::from_raw(handle);
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe extern "system" fn destroy_action_set(action_set: xr::ActionSet) -> xr::Result {
    result_of(runtime().destroy_action_set(action_set.into_raw()))
}

unsafe extern "system" fn create_action(
    action_set: xr::ActionSet,
    create_info: *const xr::ActionCreateInfo,
    action: *mut xr::Action,
) -> xr::Result {
    let Some(create_info) = (unsafe { create_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(action) = (unsafe { action.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let name = read_from(&create_info.action_name);
    let kind = create_info.action_type;
    match runtime().create_action(action_set.into_raw(), &name, kind) {
        Ok(handle) => {
            *action = xr::Action::from_raw(handle);
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe extern "system" fn destroy_action(action: xr::Action) -> xr::Result {
    result_of(runtime().destroy_action(action.into_raw()))
}

unsafe extern "system" fn suggest_bindings(
    instance: xr::Instance,
    suggested_bindings: *const xr::InteractionProfileSuggestedBinding,
) -> xr::Result {
    let Some(suggested_bindings) = (unsafe { suggested_bindings.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let count = suggested_bindings.count_suggested_bindings as usize;
    if suggested_bindings.suggested_bindings.is_null() || count == 0 {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let listed =
        unsafe { std::slice::from_raw_parts(suggested_bindings.suggested_bindings, count) };
    let mut suggested = Vec::new();
    for binding in listed {
        suggested.push((binding.action.into_raw(), binding.binding.into_raw()));
    }
    let profile = suggested_bindings.interaction_profile.into_raw();
    result_of(runtime().suggest_bindings(instance.into_raw(), profile, &suggested))
}

unsafe extern "system" fn attach_action_sets(
    session: xr::Session,
    attach_info: *const xr::SessionActionSetsAttachInfo,
) -> xr::Result {
    let Some(attach_info) = (unsafe { attach_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if attach_info.action_sets.is_null() {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let count = attach_info.count_action_sets as usize;
    let action_sets = unsafe { std::slice::from_raw_parts(attach_info.action_sets, count) };
    let mut handles = Vec::new();
    for action_set in action_sets {
        handles.push(action_set.into_raw());
    }
    result_of(runtime().attach_action_sets(session.into_raw(), &handles))
}

unsafe extern "system" fn sync_actions(
    session: xr::Session,
    sync_info: *const xr::ActionsSyncInfo,
) -> xr::Result {
    if sync_info.is_null() {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    match runtime().sync_actions(session.into_raw(), now_nanos()) {
        Ok(Synced::Focused) => xr::Result::SUCCESS,
        Ok(Synced::NotFocused) => xr::Result::SESSION_NOT_FOCUSED,
        Err(error) => error,
    }
}

unsafe fn action_value(
    session: xr::Session,
    get_info: *const xr::ActionStateGetInfo,
    kind: xr::ActionType,
) -> Result<Value, xr::Result> {
    let Some(get_info) = (unsafe { get_info.as_ref() }) else {
        return Err(xr::Result::ERROR_VALIDATION_FAILURE);
    };
    let action = get_info.action.into_raw();
    let hand = get_info.subaction_path.into_raw();
    runtime().action_value(session.into_raw(), action, kind, hand)
}

unsafe extern "system" fn get_action_state_boolean(
    session: xr::Session,
    get_info: *const xr::ActionStateGetInfo,
    state: *mut xr::ActionStateBoolean,
) -> xr::Result {
    let Some(state) = (unsafe { state.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let kind = xr::ActionType::BOOLEAN_INPUT;
    let value = match unsafe { action_value(session, get_info, kind) } {
        Ok(value) => value,
        Err(error) => return error,
    };
    state.current_state = (value.x > 0.0).into();
    state.changed_since_last_sync = value.changed.into();
    state.last_change_time = xr::Time::from_nanos(value.last_change_nanos);
    state.is_active = value.active.into();
    xr::Result::SUCCESS
}

unsafe extern "system" fn get_action_state_float(
    session: xr::Session,
    get_info: *const xr::ActionStateGetInfo,
    state: *mut xr::ActionStateFloat,
) -> xr::Result {
    let Some(state) = (unsafe { state.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let kind = xr::ActionType::FLOAT_INPUT;
    let value = match unsafe { action_value(session, get_info, kind) } {
        Ok(value) => value,
        Err(error) => return error,
    };
    state.current_state = value.x;
    state.changed_since_last_sync = value.changed.into();
    state.last_change_time = xr::Time::from_nanos(value.last_change_nanos);
    state.is_active = value.active.into();
    xr::Result::SUCCESS
}

unsafe extern "system" fn get_action_state_vector2f(
    session: xr::Session,
    get_info: *const xr::ActionStateGetInfo,
    state: *mut xr::ActionStateVector2f,
) -> xr::Result {
    let Some(state) = (unsafe { state.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let kind = xr::ActionType::VECTOR2F_INPUT;
    let value = match unsafe { action_value(session, get_info, kind) } {
        Ok(value) => value,
        Err(error) => return error,
    };
    state.current_state = xr::Vector2f {
        x: value.x,
        y: value.y,
    };
    state.changed_since_last_sync = value.changed.into();
    state.last_change_time = xr::Time::from_nanos(value.last_change_nanos);
    state.is_active = value.active.into();
    xr::Result::SUCCESS
}

unsafe extern "system" fn get_action_state_pose(
    session: xr::Session,
    get_info: *const xr::ActionStateGetInfo,
    state: *mut xr::ActionStatePose,
) -> xr::Result {
    let Some(state) = (unsafe { state.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let kind = xr::ActionType::POSE_INPUT;
    let value = match unsafe { action_value(session, get_info, kind) } {
        Ok(value) => value,
        Err(error) => return error,
    };
    state.is_active = value.active.into();
    xr::Result::SUCCESS
}

unsafe extern "system" fn get_current_interaction_profile(
    session: xr::Session,
    top_level_user_path: xr::Path,
    interaction_profile: *mut xr::InteractionProfileState,
) -> xr::Result {
    let Some(interaction_profile) = (unsafe { interaction_profile.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let hand = top_level_user_path.into_raw();
    match runtime().current_profile(session.into_raw(), hand) {
        Ok(profile) => {
            interaction_profile.interaction_profile = xr::Path::from_raw(profile);
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe extern "system" fn enumerate_bound_sources(
    session: xr::Session,
    enumerate_info: *const xr::BoundSourcesForActionEnumerateInfo,
    capacity: u32,
    count_output: *mut u32,
    sources: *mut xr::Path,
) -> xr::Result {
    let Some(enumerate_info) = (unsafe { enumerate_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let action = enumerate_info.action.into_raw();
    let bound = match runtime().bound_sources(session.into_raw(), action) {
        Ok(bound) => bound,
        Err(error) => return error,
    };
    let mut paths = Vec::new();
    for source in bound {
        paths.push(xr::Path::from_raw(source));
    }
    unsafe { write_list(&paths, capacity, count_output, sources) }
}

unsafe extern "system" fn get_input_source_name(
    session: xr::Session,
    get_info: *const xr::InputSourceLocalizedNameGetInfo,
    capacity: u32,
    count_output: *mut u32,
    buffer: *mut c_char,
) -> xr::Result {
    let Some(get_info) = (unsafe { get_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let source = get_info.source_path.into_raw();
    match runtime().source_name(session.into_raw(), source) {
        Ok(name) => unsafe { write_text(&name, capacity, count_output, buffer) },
        Err(error) => error,
    }
}

unsafe extern "system" fn apply_haptic_feedback(
    session: xr::Session,
    haptic_action_info: *const xr::HapticActionInfo,
    haptic_feedback: *const xr::HapticBaseHeader,
) -> xr::Result {
    let Some(info) = (unsafe { haptic_action_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(header) = (unsafe { haptic_feedback.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if header.ty != xr::StructureType::HAPTIC_VIBRATION {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let vibration = unsafe { &*haptic_feedback.cast::<xr::HapticVibration>() };
    let action = info.action.into_raw();
    let hand = info.subaction_path.into_raw();
    let length_nanos = vibration.duration.as_nanos();
    let strength = vibration.amplitude;
    result_of(runtime().vibrate(session.into_raw(), action, hand, strength, length_nanos))
}

unsafe extern "system" fn stop_haptic_feedback(
    session: xr::Session,
    haptic_action_info: *const xr::HapticActionInfo,
) -> xr::Result {
    let Some(info) = (unsafe { haptic_action_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let action = info.action.into_raw();
    let hand = info.subaction_path.into_raw();
    result_of(runtime().stop_vibrating(session.into_raw(), action, hand))
}

unsafe extern "system" fn enumerate_vive_tracker_paths(
    instance: xr::Instance,
    capacity: u32,
    count_output: *mut u32,
    paths: *mut xr::ViveTrackerPathsHTCX,
) -> xr::Result {
    let trackers = match runtime().tracker_paths(instance.into_raw()) {
        Ok(trackers) => trackers,
        Err(error) => return error,
    };
    let paths = match unsafe { output_slice(trackers.len(), capacity, count_output, paths) } {
        Ok(Some(paths)) => paths,
        Ok(None) => return xr::Result::SUCCESS,
        Err(error) => return error,
    };
    for (place, (lasting, by_role)) in trackers.into_iter().enumerate() {
        paths[place].persistent_path = xr::Path::from_raw(lasting);
        paths[place].role_path = xr::Path::from_raw(by_role);
    }
    xr::Result::SUCCESS
}

unsafe fn poll_profile_change(
    instance: xr::Instance,
    event_data: *mut xr::EventDataBuffer,
) -> xr::Result {
    let polled = runtime().poll_profile_change(instance.into_raw());
    let session = match polled {
        Ok(Some(session)) => session,
        Ok(None) => return xr::Result::EVENT_UNAVAILABLE,
        Err(error) => return error,
    };
    let event = xr::EventDataInteractionProfileChanged {
        ty: xr::StructureType::EVENT_DATA_INTERACTION_PROFILE_CHANGED,
        next: std::ptr::null(),
        session: xr::Session::from_raw(session),
    };
    let event_data = event_data.cast::<xr::EventDataInteractionProfileChanged>();
    unsafe { event_data.write(event) };
    xr::Result::SUCCESS
}

unsafe extern "system" fn poll_event(
    instance: xr::Instance,
    event_data: *mut xr::EventDataBuffer,
) -> xr::Result {
    if event_data.is_null() {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let polled = runtime().poll_event(instance.into_raw());
    let change = match polled {
        Ok(Some(change)) => change,
        Ok(None) => return unsafe { poll_profile_change(instance, event_data) },
        Err(error) => return error,
    };
    let event = xr::EventDataSessionStateChanged {
        ty: xr::StructureType::EVENT_DATA_SESSION_STATE_CHANGED,
        next: std::ptr::null(),
        session: xr::Session::from_raw(change.session),
        state: change.state,
        time: xr::Time::from_nanos(now_nanos()),
    };
    let event_data = event_data.cast::<xr::EventDataSessionStateChanged>();
    unsafe { event_data.write(event) };
    xr::Result::SUCCESS
}

unsafe extern "system" fn begin_session(
    session: xr::Session,
    begin_info: *const xr::SessionBeginInfo,
) -> xr::Result {
    let Some(begin_info) = (unsafe { begin_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let view_configuration = begin_info.primary_view_configuration_type;
    result_of(runtime().begin_session(session.into_raw(), view_configuration))
}

unsafe extern "system" fn end_session(session: xr::Session) -> xr::Result {
    result_of(runtime().end_session(session.into_raw()))
}

unsafe extern "system" fn request_exit_session(session: xr::Session) -> xr::Result {
    result_of(runtime().request_exit_session(session.into_raw()))
}

unsafe extern "system" fn wait_frame(
    session: xr::Session,
    _wait_info: *const xr::FrameWaitInfo,
    frame_state: *mut xr::FrameState,
) -> xr::Result {
    let Some(frame_state) = (unsafe { frame_state.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let waited = runtime().wait_frame(session.into_raw(), now_nanos());
    let next_frame = match waited {
        Ok(next_frame) => next_frame,
        Err(error) => return error,
    };
    sleep_until(next_frame.timing.wake_at_nanos);
    if let Err(error) = runtime().update_head(session.into_raw()) {
        return error;
    }
    frame_state.predicted_display_time = xr::Time::from_nanos(next_frame.timing.display_at_nanos);
    frame_state.predicted_display_period = xr::Duration::from_nanos(FRAME_PERIOD_NANOS);
    frame_state.should_render = next_frame.should_render.into();
    xr::Result::SUCCESS
}

fn sleep_until(wake_at_nanos: i64) {
    let nanos_left = wake_at_nanos - now_nanos();
    if nanos_left > 0 {
        std::thread::sleep(Duration::from_nanos(nanos_left as u64));
    }
}

unsafe extern "system" fn begin_frame(
    session: xr::Session,
    _begin_info: *const xr::FrameBeginInfo,
) -> xr::Result {
    match runtime().begin_frame(session.into_raw()) {
        Ok(Begun::Fresh) => xr::Result::SUCCESS,
        Ok(Begun::DiscardedPrevious) => xr::Result::FRAME_DISCARDED,
        Err(error) => error,
    }
}

unsafe extern "system" fn end_frame(
    session: xr::Session,
    end_info: *const xr::FrameEndInfo,
) -> xr::Result {
    let Some(end_info) = (unsafe { end_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let blend_mode = end_info.environment_blend_mode;
    let layers = unsafe { layers_of(end_info) };
    let session = session.into_raw();
    result_of(runtime().end_frame(session, blend_mode, &layers.views, &layers.extra))
}

struct Layers {
    views: Vec<LayerView>,
    extra: Vec<ExtraLayer>,
}

fn view_of(sub_image: &xr::SwapchainSubImage) -> LayerView {
    let rect = sub_image.image_rect;
    LayerView {
        swapchain: sub_image.swapchain.into_raw(),
        layer: sub_image.image_array_index,
        x: rect.offset.x,
        y: rect.offset.y,
        width: rect.extent.width,
        height: rect.extent.height,
    }
}

fn alpha_of(flags: xr::CompositionLayerFlags) -> LayerAlpha {
    if !flags.contains(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA) {
        return LayerAlpha::Opaque;
    }
    if flags.contains(xr::CompositionLayerFlags::UNPREMULTIPLIED_ALPHA) {
        return LayerAlpha::Straight;
    }
    LayerAlpha::Premultiplied
}

fn eyes_seeing(visibility: xr::EyeVisibility) -> SeenBy {
    if visibility == xr::EyeVisibility::LEFT {
        return SeenBy::OneEye(Eye::Left);
    }
    if visibility == xr::EyeVisibility::RIGHT {
        return SeenBy::OneEye(Eye::Right);
    }
    SeenBy::BothEyes
}

fn quad_layer(quad: &xr::CompositionLayerQuad) -> ExtraLayer {
    ExtraLayer {
        view: view_of(&quad.sub_image),
        alpha: alpha_of(quad.layer_flags),
        place: ExtraPlace::Quad {
            space: quad.space.into_raw(),
            pose: quad.pose,
            width: quad.size.width,
            height: quad.size.height,
            seen_by: eyes_seeing(quad.eye_visibility),
        },
    }
}

unsafe fn eye_views<'a>(
    projection: &xr::CompositionLayerProjection,
) -> &'a [xr::CompositionLayerProjectionView] {
    if projection.views.is_null() {
        return &[];
    }
    let view_count = projection.view_count as usize;
    unsafe { std::slice::from_raw_parts(projection.views, view_count) }
}

unsafe fn layers_of(end_info: &xr::FrameEndInfo) -> Layers {
    let mut found = Layers {
        views: Vec::new(),
        extra: Vec::new(),
    };
    if end_info.layers.is_null() {
        return found;
    }
    let layer_count = end_info.layer_count as usize;
    let layers = unsafe { std::slice::from_raw_parts(end_info.layers, layer_count) };
    for (index, layer) in layers.iter().enumerate() {
        let Some(header) = (unsafe { layer.as_ref() }) else {
            continue;
        };
        if header.ty == xr::StructureType::COMPOSITION_LAYER_QUAD {
            let quad = unsafe { &*layer.cast::<xr::CompositionLayerQuad>() };
            found.extra.push(quad_layer(quad));
        }
        if header.ty != xr::StructureType::COMPOSITION_LAYER_PROJECTION {
            continue;
        }
        let projection = unsafe { &*layer.cast::<xr::CompositionLayerProjection>() };
        let eye_views = unsafe { eye_views(projection) };
        if index == 0 {
            for eye_view in eye_views {
                found.views.push(view_of(&eye_view.sub_image));
            }
            continue;
        }
        for (eye_view, eye) in eye_views.iter().zip([Eye::Left, Eye::Right]) {
            found.extra.push(ExtraLayer {
                view: view_of(&eye_view.sub_image),
                alpha: alpha_of(projection.layer_flags),
                place: ExtraPlace::WholeEye(eye),
            });
        }
    }
    found
}

unsafe extern "system" fn enumerate_swapchain_formats(
    session: xr::Session,
    capacity: u32,
    count_output: *mut u32,
    formats: *mut i64,
) -> xr::Result {
    if let Err(error) = runtime().check_session(session.into_raw()) {
        return error;
    }
    unsafe { write_list(&FORMATS, capacity, count_output, formats) }
}

unsafe extern "system" fn create_swapchain(
    session: xr::Session,
    create_info: *const xr::SwapchainCreateInfo,
    swapchain: *mut xr::Swapchain,
) -> xr::Result {
    let Some(create_info) = (unsafe { create_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(swapchain) = (unsafe { swapchain.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let request = SwapchainRequest {
        format: create_info.format,
        width: create_info.width,
        height: create_info.height,
        sample_count: create_info.sample_count,
        face_count: create_info.face_count,
        array_size: create_info.array_size,
        mip_count: create_info.mip_count,
    };
    let created = runtime().create_swapchain(session.into_raw(), &request);
    let handle = match created {
        Ok(handle) => handle,
        Err(error) => return error,
    };
    let made = match graphics().as_mut() {
        Some(graphics) => graphics.create_images(handle, &request),
        None => return xr::Result::ERROR_RUNTIME_FAILURE,
    };
    let shared = match made {
        Ok(shared) => shared,
        Err(error) => {
            log(&format!(
                "Vulkan could not make the swapchain images: {error:?}"
            ));
            let _ = runtime().destroy_swapchain(handle);
            return xr::Result::ERROR_RUNTIME_FAILURE;
        }
    };
    let told = runtime().share_swapchain(
        handle,
        shared.memory_size,
        shared.memory_type,
        &shared.files,
    );
    if let Err(error) = told {
        let _ = destroy_swapchain_everywhere(handle);
        return error;
    }
    *swapchain = xr::Swapchain::from_raw(handle);
    xr::Result::SUCCESS
}

fn destroy_swapchain_everywhere(handle: u64) -> Result<(), xr::Result> {
    let destroyed = runtime().destroy_swapchain(handle);
    if destroyed.is_ok()
        && let Some(graphics) = graphics().as_mut()
    {
        graphics.destroy_images(handle);
    }
    destroyed
}

unsafe extern "system" fn destroy_swapchain(swapchain: xr::Swapchain) -> xr::Result {
    result_of(destroy_swapchain_everywhere(swapchain.into_raw()))
}

unsafe extern "system" fn enumerate_swapchain_images(
    swapchain: xr::Swapchain,
    capacity: u32,
    count_output: *mut u32,
    images: *mut xr::SwapchainImageBaseHeader,
) -> xr::Result {
    if let Err(error) = runtime().check_swapchain(swapchain.into_raw()) {
        return error;
    }
    let vulkan_images = match graphics().as_ref() {
        Some(graphics) => graphics.images_of(swapchain.into_raw()),
        None => None,
    };
    let Some(vulkan_images) = vulkan_images else {
        return xr::Result::ERROR_RUNTIME_FAILURE;
    };
    let images = images.cast::<xr::SwapchainImageVulkanKHR>();
    let length = vulkan_images.len();
    let images = match unsafe { output_slice(length, capacity, count_output, images) } {
        Ok(Some(images)) => images,
        Ok(None) => return xr::Result::SUCCESS,
        Err(error) => return error,
    };
    for (image, vulkan_image) in images.iter_mut().zip(vulkan_images) {
        image.image = vulkan_image;
    }
    xr::Result::SUCCESS
}

unsafe extern "system" fn acquire_swapchain_image(
    swapchain: xr::Swapchain,
    _acquire_info: *const xr::SwapchainImageAcquireInfo,
    index: *mut u32,
) -> xr::Result {
    let Some(index) = (unsafe { index.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    match runtime().acquire_image(swapchain.into_raw()) {
        Ok(image) => {
            *index = image;
            xr::Result::SUCCESS
        }
        Err(error) => error,
    }
}

unsafe extern "system" fn wait_swapchain_image(
    swapchain: xr::Swapchain,
    wait_info: *const xr::SwapchainImageWaitInfo,
) -> xr::Result {
    if wait_info.is_null() {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let waited = runtime().wait_for_image(swapchain.into_raw());
    let image = match waited {
        Ok(image) => image,
        Err(error) => return error,
    };
    let taken = match graphics().as_ref() {
        Some(graphics) => graphics.take_for_drawing(swapchain.into_raw(), image),
        None => return xr::Result::ERROR_RUNTIME_FAILURE,
    };
    vulkan_result_of(taken)
}

fn vulkan_result_of(outcome: Result<(), ash::vk::Result>) -> xr::Result {
    match outcome {
        Ok(()) => xr::Result::SUCCESS,
        Err(error) => {
            log(&format!("Vulkan could not hand over an image: {error:?}"));
            xr::Result::ERROR_RUNTIME_FAILURE
        }
    }
}

unsafe extern "system" fn release_swapchain_image(
    swapchain: xr::Swapchain,
    _release_info: *const xr::SwapchainImageReleaseInfo,
) -> xr::Result {
    let released = runtime().release_image(swapchain.into_raw());
    let image = match released {
        Ok(image) => image,
        Err(error) => return error,
    };
    let given = match graphics().as_ref() {
        Some(graphics) => graphics.give_to_the_server(swapchain.into_raw(), image),
        None => return xr::Result::ERROR_RUNTIME_FAILURE,
    };
    vulkan_result_of(given)
}

fn flags_and_pose(located: Option<xr::Posef>) -> (xr::SpaceLocationFlags, xr::Posef) {
    match located {
        Some(pose) => {
            let everything = xr::SpaceLocationFlags::ORIENTATION_VALID
                | xr::SpaceLocationFlags::POSITION_VALID
                | xr::SpaceLocationFlags::ORIENTATION_TRACKED
                | xr::SpaceLocationFlags::POSITION_TRACKED;
            (everything, pose)
        }
        None => (xr::SpaceLocationFlags::EMPTY, xr::Posef::IDENTITY),
    }
}

unsafe extern "system" fn locate_space(
    space: xr::Space,
    base_space: xr::Space,
    _time: xr::Time,
    location: *mut xr::SpaceLocation,
) -> xr::Result {
    let Some(location) = (unsafe { location.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let located = match runtime().locate_space(space.into_raw(), base_space.into_raw()) {
        Ok(located) => located,
        Err(error) => return error,
    };
    (location.location_flags, location.pose) = flags_and_pose(located);
    xr::Result::SUCCESS
}

unsafe extern "system" fn locate_spaces(
    session: xr::Session,
    locate_info: *const xr::SpacesLocateInfo,
    locations: *mut xr::SpaceLocations,
) -> xr::Result {
    let Some(locate_info) = (unsafe { locate_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(locations) = (unsafe { locations.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    if let Err(error) = runtime().check_session(session.into_raw()) {
        return error;
    }
    let count = locate_info.space_count as usize;
    let nothing_to_fill = locate_info.spaces.is_null() || locations.locations.is_null();
    if count == 0 || nothing_to_fill || locations.location_count != locate_info.space_count {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    }
    let spaces = unsafe { std::slice::from_raw_parts(locate_info.spaces, count) };
    let filled = unsafe { std::slice::from_raw_parts_mut(locations.locations, count) };
    let base = locate_info.base_space.into_raw();
    for (space, location) in spaces.iter().zip(filled) {
        let located = match runtime().locate_space(space.into_raw(), base) {
            Ok(located) => located,
            Err(error) => return error,
        };
        (location.location_flags, location.pose) = flags_and_pose(located);
    }
    xr::Result::SUCCESS
}

unsafe extern "system" fn locate_views(
    session: xr::Session,
    view_locate_info: *const xr::ViewLocateInfo,
    view_state: *mut xr::ViewState,
    capacity: u32,
    count_output: *mut u32,
    views: *mut xr::View,
) -> xr::Result {
    let Some(view_locate_info) = (unsafe { view_locate_info.as_ref() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let Some(view_state) = (unsafe { view_state.as_mut() }) else {
        return xr::Result::ERROR_VALIDATION_FAILURE;
    };
    let view_configuration = view_locate_info.view_configuration_type;
    let base = view_locate_info.space.into_raw();
    let located = runtime().locate_views(session.into_raw(), view_configuration, base);
    let eyes = match located {
        Ok(eyes) => eyes,
        Err(error) => return error,
    };
    let views = match unsafe { output_slice(EYE_COUNT, capacity, count_output, views) } {
        Ok(Some(views)) => views,
        Ok(None) => return xr::Result::SUCCESS,
        Err(error) => return error,
    };
    view_state.view_state_flags = match eyes {
        Some(_) => {
            xr::ViewStateFlags::ORIENTATION_VALID
                | xr::ViewStateFlags::POSITION_VALID
                | xr::ViewStateFlags::ORIENTATION_TRACKED
                | xr::ViewStateFlags::POSITION_TRACKED
        }
        None => xr::ViewStateFlags::EMPTY,
    };
    let poses = eyes.unwrap_or([xr::Posef::IDENTITY; EYE_COUNT]);
    let each_eye = [Eye::Left, Eye::Right];
    for ((view, pose), eye) in views.iter_mut().zip(poses).zip(each_eye) {
        let sees = field_of_view(eye);
        view.pose = pose;
        view.fov = xr::Fovf {
            angle_left: sees.left,
            angle_right: sees.right,
            angle_up: sees.up,
            angle_down: sees.down,
        };
    }
    xr::Result::SUCCESS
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
        assert_eq!(count, 4);
    }

    #[test]
    fn every_built_extension_is_offered() {
        let mut count = 0;
        let empty = xr::ExtensionProperties {
            ty: xr::StructureType::EXTENSION_PROPERTIES,
            next: null_mut(),
            extension_name: [0; xr::MAX_EXTENSION_NAME_SIZE],
            extension_version: 0,
        };
        let mut properties = [empty; 4];

        let result = unsafe {
            enumerate_instance_extension_properties(null(), 4, &mut count, properties.as_mut_ptr())
        };

        let mut names = Vec::new();
        for property in &properties {
            names.push(read_from(&property.extension_name));
        }
        assert_eq!(result, xr::Result::SUCCESS);
        assert_eq!(count, 4);
        assert_eq!(
            names,
            [
                "XR_KHR_vulkan_enable",
                "XR_KHR_vulkan_enable2",
                "XR_HTCX_vive_tracker_interaction",
                "XR_FB_display_refresh_rate"
            ]
        );
        assert_eq!(properties[3].extension_version, 1);
    }

    #[test]
    fn a_loader_that_only_knows_openxr_1_0_is_still_answered() {
        let mut old_loader = loader_info();
        old_loader.max_api_version = xr::Version::new(1, 0, 4095);

        assert!(loader_speaks_our_version(&old_loader));
    }

    fn sub_image_of(swapchain: u64) -> xr::SwapchainSubImage {
        xr::SwapchainSubImage {
            swapchain: xr::Swapchain::from_raw(swapchain),
            image_rect: xr::Rect2Di {
                offset: xr::Offset2Di { x: 0, y: 0 },
                extent: xr::Extent2Di {
                    width: 64,
                    height: 32,
                },
            },
            image_array_index: 0,
        }
    }

    fn eye_view_of(swapchain: u64) -> xr::CompositionLayerProjectionView {
        xr::CompositionLayerProjectionView {
            ty: xr::StructureType::COMPOSITION_LAYER_PROJECTION_VIEW,
            next: null(),
            pose: xr::Posef::IDENTITY,
            fov: xr::Fovf {
                angle_left: -1.0,
                angle_right: 1.0,
                angle_up: 1.0,
                angle_down: -1.0,
            },
            sub_image: sub_image_of(swapchain),
        }
    }

    fn projection_of(
        eye_views: &[xr::CompositionLayerProjectionView],
        layer_flags: xr::CompositionLayerFlags,
    ) -> xr::CompositionLayerProjection {
        xr::CompositionLayerProjection {
            ty: xr::StructureType::COMPOSITION_LAYER_PROJECTION,
            next: null(),
            layer_flags,
            space: xr::Space::from_raw(1),
            view_count: eye_views.len() as u32,
            views: eye_views.as_ptr(),
        }
    }

    #[test]
    fn the_first_picture_is_the_base_and_the_rest_are_extra_layers() {
        let see_through = xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA;
        let straight = see_through | xr::CompositionLayerFlags::UNPREMULTIPLIED_ALPHA;
        let world_views = [eye_view_of(11), eye_view_of(12)];
        let hud_views = [eye_view_of(21), eye_view_of(22)];
        let world = projection_of(&world_views, xr::CompositionLayerFlags::EMPTY);
        let hud = projection_of(&hud_views, see_through);
        let sign = xr::CompositionLayerQuad {
            ty: xr::StructureType::COMPOSITION_LAYER_QUAD,
            next: null(),
            layer_flags: straight,
            space: xr::Space::from_raw(5),
            eye_visibility: xr::EyeVisibility::RIGHT,
            sub_image: sub_image_of(31),
            pose: xr::Posef::IDENTITY,
            size: xr::Extent2Df {
                width: 2.0,
                height: 1.0,
            },
        };
        let layers = [
            (&raw const world).cast::<xr::CompositionLayerBaseHeader>(),
            (&raw const hud).cast::<xr::CompositionLayerBaseHeader>(),
            (&raw const sign).cast::<xr::CompositionLayerBaseHeader>(),
        ];
        let end_info = xr::FrameEndInfo {
            ty: xr::StructureType::FRAME_END_INFO,
            next: null(),
            display_time: xr::Time::from_nanos(0),
            environment_blend_mode: xr::EnvironmentBlendMode::OPAQUE,
            layer_count: 3,
            layers: layers.as_ptr(),
        };

        let found = unsafe { layers_of(&end_info) };

        assert_eq!(found.views.len(), 2);
        assert_eq!(found.views[1].swapchain, 12);
        assert_eq!(found.extra.len(), 3);
        assert_eq!(found.extra[0].view.swapchain, 21);
        assert_eq!(found.extra[0].place, ExtraPlace::WholeEye(Eye::Left));
        assert_eq!(found.extra[1].place, ExtraPlace::WholeEye(Eye::Right));
        assert_eq!(found.extra[1].alpha, LayerAlpha::Premultiplied);
        assert_eq!(found.extra[2].alpha, LayerAlpha::Straight);
        let ExtraPlace::Quad {
            space,
            width,
            seen_by,
            ..
        } = found.extra[2].place
        else {
            panic!("expected a quad");
        };
        assert_eq!((space, width), (5, 2.0));
        assert_eq!(seen_by, SeenBy::OneEye(Eye::Right));
    }

    #[test]
    fn a_located_space_has_every_flag_and_a_lost_one_has_none() {
        let (found, pose) = flags_and_pose(Some(xr::Posef::IDENTITY));
        let (lost, _) = flags_and_pose(None);

        assert!(found.contains(xr::SpaceLocationFlags::POSITION_TRACKED));
        assert!(found.contains(xr::SpaceLocationFlags::ORIENTATION_VALID));
        assert_eq!(pose.orientation.w, 1.0);
        assert_eq!(lost, xr::SpaceLocationFlags::EMPTY);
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

        let other = xr::StructureType::SYSTEM_GET_INFO;
        let vulkan_address: *const xr::BaseInStructure = &vulkan;

        assert_eq!(
            unsafe { find_in_chain(&something_else, wanted) },
            vulkan_address
        );
        assert!(unsafe { find_in_chain(&vulkan, other) }.is_null());
        assert!(unsafe { find_in_chain(null(), wanted) }.is_null());
    }

    fn create_test_instance() -> xr::Instance {
        let mut application_info: xr::ApplicationInfo = unsafe { std::mem::zeroed() };
        application_info.api_version = API_VERSION;
        let create_info = xr::InstanceCreateInfo {
            ty: xr::StructureType::INSTANCE_CREATE_INFO,
            next: null(),
            create_flags: xr::InstanceCreateFlags::EMPTY,
            application_info,
            enabled_api_layer_count: 0,
            enabled_api_layer_names: null(),
            enabled_extension_count: 0,
            enabled_extension_names: null(),
        };
        let mut instance = xr::Instance::NULL;
        let result = unsafe { create_instance(&create_info, &mut instance) };
        assert_eq!(result, xr::Result::SUCCESS);
        instance
    }

    fn check_paths(instance: xr::Instance) {
        let text = CString::new("/user/hand/left").unwrap();
        let mut path = xr::Path::NULL;
        let mut count = 0;
        let mut buffer = [7; 32];

        let made = unsafe { string_to_path(instance, text.as_ptr(), &mut path) };
        let read = unsafe { path_to_string(instance, path, 32, &mut count, buffer.as_mut_ptr()) };

        assert_eq!(made, xr::Result::SUCCESS);
        assert_eq!(read, xr::Result::SUCCESS);
        assert_eq!(count, 16);
        assert_eq!(read_from(&buffer), "/user/hand/left");
    }

    fn check_actions(instance: xr::Instance) {
        let mut set_info: xr::ActionSetCreateInfo = unsafe { std::mem::zeroed() };
        copy_into(&mut set_info.action_set_name, "gameplay");
        let mut action_info: xr::ActionCreateInfo = unsafe { std::mem::zeroed() };
        copy_into(&mut action_info.action_name, "grab");
        action_info.action_type = xr::ActionType::FLOAT_INPUT;
        let mut action_set = xr::ActionSet::NULL;
        let mut action = xr::Action::NULL;

        let made_set = unsafe { create_action_set(instance, &set_info, &mut action_set) };
        let made_action = unsafe { create_action(action_set, &action_info, &mut action) };
        let same_name = unsafe { create_action(action_set, &action_info, &mut action) };

        assert_eq!(made_set, xr::Result::SUCCESS);
        assert_eq!(made_action, xr::Result::SUCCESS);
        assert_eq!(same_name, xr::Result::ERROR_NAME_DUPLICATED);
        assert_eq!(unsafe { destroy_action(action) }, xr::Result::SUCCESS);
        assert_eq!(
            unsafe { destroy_action_set(action_set) },
            xr::Result::SUCCESS
        );
    }

    #[test]
    fn paths_and_actions_work_through_the_c_functions() {
        let instance = create_test_instance();

        check_paths(instance);
        check_actions(instance);

        assert_eq!(unsafe { destroy_instance(instance) }, xr::Result::SUCCESS);
    }
}
