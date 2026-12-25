use crate::log::log;
use openxr_sys as xr;

pub type Stub = extern "system" fn() -> xr::Result;

pub fn stub_for(name: &str) -> Option<Stub> {
    let stub: Stub = match name {
        "xrPollEvent" => poll_event,
        "xrResultToString" => result_to_string,
        "xrStructureTypeToString" => structure_type_to_string,
        "xrGetReferenceSpaceBoundsRect" => get_reference_space_bounds_rect,
        "xrLocateSpace" => locate_space,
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
        "xrGetCurrentInteractionProfile" => get_current_interaction_profile,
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

extern "system" fn get_reference_space_bounds_rect() -> xr::Result {
    not_built("xrGetReferenceSpaceBoundsRect")
}

extern "system" fn locate_space() -> xr::Result {
    not_built("xrLocateSpace")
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

extern "system" fn get_current_interaction_profile() -> xr::Result {
    not_built("xrGetCurrentInteractionProfile")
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
