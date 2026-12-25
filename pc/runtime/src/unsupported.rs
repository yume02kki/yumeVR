use crate::log::log;
use openxr_sys as xr;

pub type Stub = extern "system" fn() -> xr::Result;

pub fn stub_for(name: &str) -> Option<Stub> {
    let stub: Stub = match name {
        "xrPollEvent" => poll_event,
        "xrResultToString" => result_to_string,
        "xrStructureTypeToString" => structure_type_to_string,
        "xrGetSystemProperties" => get_system_properties,
        "xrEnumerateReferenceSpaces" => enumerate_reference_spaces,
        "xrCreateReferenceSpace" => create_reference_space,
        "xrGetReferenceSpaceBoundsRect" => get_reference_space_bounds_rect,
        "xrCreateActionSpace" => create_action_space,
        "xrLocateSpace" => locate_space,
        "xrDestroySpace" => destroy_space,
        "xrEnumerateSwapchainFormats" => enumerate_swapchain_formats,
        "xrCreateSwapchain" => create_swapchain,
        "xrDestroySwapchain" => destroy_swapchain,
        "xrEnumerateSwapchainImages" => enumerate_swapchain_images,
        "xrAcquireSwapchainImage" => acquire_swapchain_image,
        "xrWaitSwapchainImage" => wait_swapchain_image,
        "xrReleaseSwapchainImage" => release_swapchain_image,
        "xrBeginSession" => begin_session,
        "xrEndSession" => end_session,
        "xrRequestExitSession" => request_exit_session,
        "xrWaitFrame" => wait_frame,
        "xrBeginFrame" => begin_frame,
        "xrEndFrame" => end_frame,
        "xrLocateViews" => locate_views,
        "xrStringToPath" => string_to_path,
        "xrPathToString" => path_to_string,
        "xrCreateActionSet" => create_action_set,
        "xrDestroyActionSet" => destroy_action_set,
        "xrCreateAction" => create_action,
        "xrDestroyAction" => destroy_action,
        "xrSuggestInteractionProfileBindings" => suggest_interaction_profile_bindings,
        "xrAttachSessionActionSets" => attach_session_action_sets,
        "xrGetCurrentInteractionProfile" => get_current_interaction_profile,
        "xrGetActionStateBoolean" => get_action_state_boolean,
        "xrGetActionStateFloat" => get_action_state_float,
        "xrGetActionStateVector2f" => get_action_state_vector_2f,
        "xrGetActionStatePose" => get_action_state_pose,
        "xrSyncActions" => sync_actions,
        "xrEnumerateBoundSourcesForAction" => enumerate_bound_sources_for_action,
        "xrGetInputSourceLocalizedName" => get_input_source_localized_name,
        "xrApplyHapticFeedback" => apply_haptic_feedback,
        "xrStopHapticFeedback" => stop_haptic_feedback,
        _ => return None,
    };
    Some(stub)
}

fn not_built(name: &str) -> xr::Result {
    log(&format!("the game called {name}, which is not built yet"));
    xr::Result::ERROR_FUNCTION_UNSUPPORTED
}

extern "system" fn poll_event() -> xr::Result {
    not_built("xrPollEvent")
}

extern "system" fn result_to_string() -> xr::Result {
    not_built("xrResultToString")
}

extern "system" fn structure_type_to_string() -> xr::Result {
    not_built("xrStructureTypeToString")
}

extern "system" fn get_system_properties() -> xr::Result {
    not_built("xrGetSystemProperties")
}

extern "system" fn enumerate_reference_spaces() -> xr::Result {
    not_built("xrEnumerateReferenceSpaces")
}

extern "system" fn create_reference_space() -> xr::Result {
    not_built("xrCreateReferenceSpace")
}

extern "system" fn get_reference_space_bounds_rect() -> xr::Result {
    not_built("xrGetReferenceSpaceBoundsRect")
}

extern "system" fn create_action_space() -> xr::Result {
    not_built("xrCreateActionSpace")
}

extern "system" fn locate_space() -> xr::Result {
    not_built("xrLocateSpace")
}

extern "system" fn destroy_space() -> xr::Result {
    not_built("xrDestroySpace")
}

extern "system" fn enumerate_swapchain_formats() -> xr::Result {
    not_built("xrEnumerateSwapchainFormats")
}

extern "system" fn create_swapchain() -> xr::Result {
    not_built("xrCreateSwapchain")
}

extern "system" fn destroy_swapchain() -> xr::Result {
    not_built("xrDestroySwapchain")
}

extern "system" fn enumerate_swapchain_images() -> xr::Result {
    not_built("xrEnumerateSwapchainImages")
}

extern "system" fn acquire_swapchain_image() -> xr::Result {
    not_built("xrAcquireSwapchainImage")
}

extern "system" fn wait_swapchain_image() -> xr::Result {
    not_built("xrWaitSwapchainImage")
}

extern "system" fn release_swapchain_image() -> xr::Result {
    not_built("xrReleaseSwapchainImage")
}

extern "system" fn begin_session() -> xr::Result {
    not_built("xrBeginSession")
}

extern "system" fn end_session() -> xr::Result {
    not_built("xrEndSession")
}

extern "system" fn request_exit_session() -> xr::Result {
    not_built("xrRequestExitSession")
}

extern "system" fn wait_frame() -> xr::Result {
    not_built("xrWaitFrame")
}

extern "system" fn begin_frame() -> xr::Result {
    not_built("xrBeginFrame")
}

extern "system" fn end_frame() -> xr::Result {
    not_built("xrEndFrame")
}

extern "system" fn locate_views() -> xr::Result {
    not_built("xrLocateViews")
}

extern "system" fn string_to_path() -> xr::Result {
    not_built("xrStringToPath")
}

extern "system" fn path_to_string() -> xr::Result {
    not_built("xrPathToString")
}

extern "system" fn create_action_set() -> xr::Result {
    not_built("xrCreateActionSet")
}

extern "system" fn destroy_action_set() -> xr::Result {
    not_built("xrDestroyActionSet")
}

extern "system" fn create_action() -> xr::Result {
    not_built("xrCreateAction")
}

extern "system" fn destroy_action() -> xr::Result {
    not_built("xrDestroyAction")
}

extern "system" fn suggest_interaction_profile_bindings() -> xr::Result {
    not_built("xrSuggestInteractionProfileBindings")
}

extern "system" fn attach_session_action_sets() -> xr::Result {
    not_built("xrAttachSessionActionSets")
}

extern "system" fn get_current_interaction_profile() -> xr::Result {
    not_built("xrGetCurrentInteractionProfile")
}

extern "system" fn get_action_state_boolean() -> xr::Result {
    not_built("xrGetActionStateBoolean")
}

extern "system" fn get_action_state_float() -> xr::Result {
    not_built("xrGetActionStateFloat")
}

extern "system" fn get_action_state_vector_2f() -> xr::Result {
    not_built("xrGetActionStateVector2f")
}

extern "system" fn get_action_state_pose() -> xr::Result {
    not_built("xrGetActionStatePose")
}

extern "system" fn sync_actions() -> xr::Result {
    not_built("xrSyncActions")
}

extern "system" fn enumerate_bound_sources_for_action() -> xr::Result {
    not_built("xrEnumerateBoundSourcesForAction")
}

extern "system" fn get_input_source_localized_name() -> xr::Result {
    not_built("xrGetInputSourceLocalizedName")
}

extern "system" fn apply_haptic_feedback() -> xr::Result {
    not_built("xrApplyHapticFeedback")
}

extern "system" fn stop_haptic_feedback() -> xr::Result {
    not_built("xrStopHapticFeedback")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_is_not_built_returns_an_error() {
        let stub = stub_for("xrWaitFrame").unwrap();

        assert_eq!(stub(), xr::Result::ERROR_FUNCTION_UNSUPPORTED);
    }

    #[test]
    fn a_name_that_is_not_an_openxr_core_call_has_no_stub() {
        assert!(stub_for("xrMadeUp").is_none());
    }
}
