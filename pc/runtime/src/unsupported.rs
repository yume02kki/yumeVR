use crate::log::log;
use openxr_sys as xr;

pub type Stub = extern "system" fn() -> xr::Result;

pub fn stub_for(name: &str) -> Option<Stub> {
    let stub: Stub = match name {
        "xrResultToString" => result_to_string,
        "xrStructureTypeToString" => structure_type_to_string,
        "xrGetReferenceSpaceBoundsRect" => get_reference_space_bounds_rect,
        _ => return None,
    };
    Some(stub)
}

fn not_built(name: &str) -> xr::Result {
    log(&format!("the game called {name}, which is not built yet"));
    xr::Result::ERROR_FUNCTION_UNSUPPORTED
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_is_not_built_returns_an_error() {
        let stub = stub_for("xrResultToString").unwrap();

        assert_eq!(stub(), xr::Result::ERROR_FUNCTION_UNSUPPORTED);
    }

    #[test]
    fn a_name_that_is_not_an_openxr_core_call_has_no_stub() {
        assert!(stub_for("xrMadeUp").is_none());
    }
}
