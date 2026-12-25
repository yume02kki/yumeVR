use openxr_sys as xr;

fn is_a_name(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_uppercase())
}

pub fn result_name(result: xr::Result) -> String {
    let name = format!("{result:?}");
    let number = result.into_raw();
    if is_a_name(&name) {
        format!("XR_{name}")
    } else if number >= 0 {
        format!("XR_UNKNOWN_SUCCESS_{number}")
    } else {
        format!("XR_UNKNOWN_FAILURE_{number}")
    }
}

pub fn structure_type_name(structure_type: xr::StructureType) -> String {
    let name = format!("{structure_type:?}");
    if is_a_name(&name) {
        format!("XR_TYPE_{name}")
    } else {
        format!("XR_UNKNOWN_STRUCTURE_TYPE_{}", structure_type.into_raw())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_have_their_names_from_the_spec() {
        assert_eq!(result_name(xr::Result::SUCCESS), "XR_SUCCESS");
        assert_eq!(
            result_name(xr::Result::ERROR_VALIDATION_FAILURE),
            "XR_ERROR_VALIDATION_FAILURE"
        );
        assert_eq!(
            result_name(xr::Result::SESSION_LOSS_PENDING),
            "XR_SESSION_LOSS_PENDING"
        );
    }

    #[test]
    fn an_unknown_result_says_whether_it_is_a_success_or_a_failure() {
        assert_eq!(
            result_name(xr::Result::from_raw(123_456)),
            "XR_UNKNOWN_SUCCESS_123456"
        );
        assert_eq!(
            result_name(xr::Result::from_raw(-123_456)),
            "XR_UNKNOWN_FAILURE_-123456"
        );
    }

    #[test]
    fn structure_types_have_their_names_from_the_spec() {
        assert_eq!(
            structure_type_name(xr::StructureType::INSTANCE_CREATE_INFO),
            "XR_TYPE_INSTANCE_CREATE_INFO"
        );
        assert_eq!(
            structure_type_name(xr::StructureType::COMPOSITION_LAYER_QUAD),
            "XR_TYPE_COMPOSITION_LAYER_QUAD"
        );
    }

    #[test]
    fn an_unknown_structure_type_says_its_number() {
        assert_eq!(
            structure_type_name(xr::StructureType::from_raw(987_654)),
            "XR_UNKNOWN_STRUCTURE_TYPE_987654"
        );
    }
}
