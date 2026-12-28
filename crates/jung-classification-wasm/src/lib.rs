use jung_core::classification::ClassBreaks;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(js_name = "naturalBreaks")]
pub fn natural_breaks(values: &[f64], class_count: usize) -> Vec<f64> {
    ClassBreaks::natural_breaks(values, class_count).breaks
}

#[wasm_bindgen(js_name = "standardDeviationBreaks")]
pub fn standard_deviation_breaks(values: &[f64], deviations_each_side: usize) -> Vec<f64> {
    ClassBreaks::standard_deviation(values, deviations_each_side).breaks
}
