//! # jung-style
//!
//! Style specification parser for geospatial symbology.
//!
//! Parses a Mapbox GL-compatible JSON style spec into typed Rust structs
//! that the rendering engine (`jung-core`) consumes.

pub mod expr;
mod filter;
pub mod functions;
mod parse;

pub use filter::parse_filter;
pub use parse::{
    Color, IconAnchor, Layer, LayerType, LineCap, LineJoin, Style, StyleError, parse_css_color,
    parse_style,
};

pub use expr::{
    EvalContext, ExprValue, Expression, ExpressionError, FeatureProperties, Interpolation,
    PropertyValue, StyleValue, evaluate, parse_expression, properties_from_json, resolve_color,
    resolve_f32,
};
