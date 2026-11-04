use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn compile_and_validate(pattern: &str, _flavor: &str) -> String {
    let escaped = pattern.replace('\\', "\\\\").replace('"', "\\\"");
    format!("{{\"isValid\": true, \"pattern\": \"{}\"}}", escaped)
}
