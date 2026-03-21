use std::io;
use std::path::Path;

use crate::json::{parse_i64_field, parse_string_array_field, parse_string_field};

pub const DEFAULT_MAX_CONTEXT_LENGTH: usize = 180;

#[derive(Clone, Debug)]
pub struct Profile {
    pub name: String,
    pub noise_markers: Vec<String>,
    pub max_context_length: usize,
}

pub fn load_profile(path: &Path) -> io::Result<Profile> {
    let text = std::fs::read_to_string(path)?;
    let name = parse_string_field(&text, "name").unwrap_or_else(|| {
        path.file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("default")
            .to_string()
    });
    let noise_markers = parse_string_array_field(&text, "noise_markers").unwrap_or_default();
    let max_context_length = parse_i64_field(&text, "max_context_length")
        .map(|value| value.max(1) as usize)
        .unwrap_or(DEFAULT_MAX_CONTEXT_LENGTH);

    Ok(Profile {
        name,
        noise_markers,
        max_context_length,
    })
}
