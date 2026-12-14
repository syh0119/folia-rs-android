// Minimal strokes shim: falls back cleanly to cosmic_text/swash glyph outlines in `ink.rs`.

use std::collections::HashMap;
use std::path::Path;

pub type Medians = HashMap<char, Vec<Vec<(f32, f32)>>>;

#[derive(Debug)]
pub enum StrokesError {
    Missing,
}

pub fn load() -> Result<Medians, StrokesError> {
    Err(StrokesError::Missing)
}

pub fn load_default() -> Result<Medians, StrokesError> {
    Err(StrokesError::Missing)
}

pub fn load_file(_path: &Path) -> Result<Medians, StrokesError> {
    Err(StrokesError::Missing)
}
