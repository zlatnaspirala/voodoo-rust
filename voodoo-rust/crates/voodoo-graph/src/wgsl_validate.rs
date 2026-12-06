use naga::valid::{Capabilities, ValidationFlags, Validator};

#[derive(Debug, Clone)]
pub struct WgslValidationReport {
    pub valid: bool,
    pub error: Option<String>,
    pub wgsl_source: String,
}

/// Validates generated WGSL in pure Rust using `naga` on both native and Emscripten.
pub fn validate_wgsl(wgsl: &str) -> WgslValidationReport {
    let module = match naga::front::wgsl::parse_str(wgsl) {
        Ok(m) => m,
        Err(err) => {
            return WgslValidationReport {
                valid: false,
                error: Some(err.emit_to_string(wgsl)),
                wgsl_source: wgsl.to_string(),
            };
        }
    };

    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    match validator.validate(&module) {
        Ok(_) => WgslValidationReport {
            valid: true,
            error: None,
            wgsl_source: wgsl.to_string(),
        },
        Err(err) => WgslValidationReport {
            valid: false,
            error: Some(format!("{err}")),
            wgsl_source: wgsl.to_string(),
        },
    }
}
