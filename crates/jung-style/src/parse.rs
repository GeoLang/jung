use crate::expr::{
    EvalContext, ExprValue, Expression, ExpressionError, StyleValue, evaluate, parse_expression,
    parse_zoom_function, resolve_color, resolve_f32,
};
use crate::filter::parse_filter;
use serde::Deserialize;
use serde_json::{Map, Value};
use thiserror::Error;

/// Errors from style parsing.
#[derive(Debug, Error)]
pub enum StyleError {
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("layer \"{layer}\": {reason}")]
    Layer { layer: String, reason: String },

    #[error("the style has more than one source: {}", .0.join(", "))]
    MoreThanOneSource(Vec<String>),
}

/// An RGBA color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn with_opacity(self, opacity: f32) -> Self {
        let a = (f32::from(self.a) * opacity.clamp(0.0, 1.0)).round() as u8;
        Self { a, ..self }
    }
}

/// A parsed style definition.
#[derive(Debug, Clone)]
pub struct Style {
    pub name: String,
    pub layers: Vec<Layer>,
}

impl Style {
    pub fn only_source(&self) -> Result<Option<&str>, StyleError> {
        let mut sources: Vec<&str> = Vec::new();
        for source in self.layers.iter().filter_map(|l| l.source.as_deref()) {
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        match sources[..] {
            [] => Ok(None),
            [source] => Ok(Some(source)),
            _ => Err(StyleError::MoreThanOneSource(
                sources.into_iter().map(str::to_string).collect(),
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerType {
    Background,
    Fill,
    Line,
    Circle,
    Symbol,
}

/// Line cap style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

/// Line join style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// Which part of the icon image sits on the point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconAnchor {
    #[default]
    Center,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// A single symbology layer.
#[derive(Debug, Clone)]
pub struct Layer {
    pub id: String,
    pub layer_type: LayerType,
    pub source: Option<String>,
    pub source_layer: Option<String>,
    pub min_zoom: Option<f64>,
    pub max_zoom: Option<f64>,
    pub visible: bool,
    pub filter: Option<Expression>,
    pub fill_color: Option<StyleValue<Color>>,
    pub fill_opacity: Option<StyleValue<f32>>,
    pub stroke_color: Option<StyleValue<Color>>,
    pub stroke_width: Option<StyleValue<f32>>,
    pub line_cap: LineCap,
    pub line_join: LineJoin,
    pub line_dasharray: Option<StyleValue<Vec<f32>>>,
    pub line_offset: Option<StyleValue<f32>>,
    pub line_opacity: Option<StyleValue<f32>>,
    pub point_radius: Option<StyleValue<f32>>,
    pub icon_image: Option<StyleValue<String>>,
    pub icon_size: Option<StyleValue<f32>>,
    /// Clockwise icon rotation in degrees.
    pub icon_rotate: Option<StyleValue<f32>>,
    pub icon_anchor: IconAnchor,
    /// Extra [x, y] pixel shift applied after the anchor.
    pub icon_offset: Option<[f32; 2]>,
    pub font_families: Option<StyleValue<Vec<String>>>,
    pub font_size: Option<StyleValue<f32>>,
    pub text_field: Option<StyleValue<String>>,
    pub text_color: Option<StyleValue<Color>>,
}

impl Layer {
    pub fn new(id: impl Into<String>, layer_type: LayerType) -> Self {
        Self {
            id: id.into(),
            layer_type,
            source: None,
            source_layer: None,
            min_zoom: None,
            max_zoom: None,
            visible: true,
            filter: None,
            fill_color: None,
            fill_opacity: None,
            stroke_color: None,
            stroke_width: None,
            line_cap: LineCap::default(),
            line_join: LineJoin::default(),
            line_dasharray: None,
            line_offset: None,
            line_opacity: None,
            point_radius: None,
            icon_image: None,
            icon_size: None,
            icon_rotate: None,
            icon_anchor: IconAnchor::default(),
            icon_offset: None,
            font_families: None,
            font_size: None,
            text_field: None,
            text_color: None,
        }
    }

    pub fn draws_source(&self, source: &str, source_layer: Option<&str>) -> bool {
        self.source.as_deref() == Some(source) && self.source_layer.as_deref() == source_layer
    }

    pub fn draws_at_zoom(&self, zoom: f64) -> bool {
        self.visible
            && self.min_zoom.is_none_or(|min_zoom| zoom >= min_zoom)
            && self.max_zoom.is_none_or(|max_zoom| zoom < max_zoom)
    }

    pub fn fill_color_with_opacity(&self, ctx: &EvalContext) -> Option<Color> {
        let opacity = resolve_f32(&self.fill_opacity, ctx).unwrap_or(1.0);
        resolve_color(&self.fill_color, ctx).map(|color| color.with_opacity(opacity))
    }

    pub fn stroke_color_with_opacity(&self, ctx: &EvalContext) -> Option<Color> {
        let opacity = resolve_f32(&self.line_opacity, ctx).unwrap_or(1.0);
        resolve_color(&self.stroke_color, ctx).map(|color| color.with_opacity(opacity))
    }

    pub fn draws_feature(&self, ctx: &EvalContext) -> bool {
        self.filter
            .as_ref()
            .is_none_or(|filter| evaluate(filter, ctx) == ExprValue::Boolean(true))
    }
}

/// Intermediate JSON representation for deserialization.
#[derive(Deserialize)]
struct StyleJson {
    name: Option<String>,
    layers: Vec<LayerJson>,
}

#[derive(Deserialize)]
struct LayerJson {
    id: String,
    #[serde(rename = "type")]
    layer_type: Option<String>,
    source: Option<String>,
    #[serde(rename = "source-layer")]
    source_layer: Option<String>,
    minzoom: Option<f64>,
    maxzoom: Option<f64>,
    filter: Option<Value>,
    #[serde(default)]
    paint: Map<String, Value>,
    #[serde(default)]
    layout: Map<String, Value>,
}

/// Parse a JSON style string into a `Style`.
pub fn parse_style(json: &str) -> Result<Style, StyleError> {
    let raw: StyleJson = serde_json::from_str(json)?;

    let layers = raw
        .layers
        .iter()
        .map(|layer| {
            parse_layer(layer).map_err(|ExpressionError(reason)| StyleError::Layer {
                layer: layer.id.clone(),
                reason,
            })
        })
        .collect::<Result<_, _>>()?;

    Ok(Style {
        name: raw.name.unwrap_or_else(|| "untitled".to_string()),
        layers,
    })
}

fn parse_layer(json: &LayerJson) -> Result<Layer, ExpressionError> {
    let LayerJson { paint, layout, .. } = json;

    let layer_type = match json.layer_type.as_deref() {
        Some("background") => LayerType::Background,
        Some("fill") => LayerType::Fill,
        Some("line") => LayerType::Line,
        Some("circle") => LayerType::Circle,
        Some("symbol") => LayerType::Symbol,
        Some(other) => {
            return Err(ExpressionError(format!(
                "layer type \"{other}\" is not supported"
            )));
        }
        None => return Err(ExpressionError("the layer has no type".to_string())),
    };
    if json.source.is_none() && layer_type != LayerType::Background {
        return Err(ExpressionError("the layer has no source".to_string()));
    }
    let (fill_color, fill_opacity) = match layer_type {
        LayerType::Background => ("background-color", "background-opacity"),
        LayerType::Circle => ("circle-color", "circle-opacity"),
        LayerType::Fill | LayerType::Line | LayerType::Symbol => ("fill-color", "fill-opacity"),
    };

    Ok(Layer {
        source: json.source.clone(),
        source_layer: json.source_layer.clone(),
        min_zoom: json.minzoom,
        max_zoom: json.maxzoom,
        visible: enum_name(layout, "visibility")? != Some("none"),
        filter: json
            .filter
            .as_ref()
            .map(|filter| parse_filter(filter).map_err(|error| in_property("filter", error)))
            .transpose()?,
        fill_color: style_value(paint, fill_color)?,
        fill_opacity: style_value(paint, fill_opacity)?,
        stroke_color: style_value(paint, "line-color")?,
        stroke_width: style_value(paint, "line-width")?,
        line_cap: enum_name(layout, "line-cap")?
            .map(parse_line_cap)
            .unwrap_or_default(),
        line_join: enum_name(layout, "line-join")?
            .map(parse_line_join)
            .unwrap_or_default(),
        line_dasharray: style_value(paint, "line-dasharray")?,
        line_offset: style_value(paint, "line-offset")?,
        line_opacity: style_value(paint, "line-opacity")?,
        point_radius: style_value(paint, "circle-radius")?,
        icon_image: style_value(layout, "icon-image")?,
        icon_size: style_value(layout, "icon-size")?,
        icon_rotate: style_value(layout, "icon-rotate")?,
        icon_anchor: enum_name(layout, "icon-anchor")?
            .map(parse_icon_anchor)
            .unwrap_or_default(),
        icon_offset: icon_offset(layout)?,
        font_families: style_value(layout, "text-font")?,
        font_size: style_value(layout, "text-size")?,
        text_field: style_value(layout, "text-field")?,
        text_color: style_value(paint, "text-color")?,
        ..Layer::new(&json.id, layer_type)
    })
}

fn in_property(name: &str, ExpressionError(reason): ExpressionError) -> ExpressionError {
    ExpressionError(format!("{name}: {reason}"))
}

trait StyleProperty: Sized {
    const DESCRIPTION: &str;
    const INTERPOLATES: bool;
    fn from_json(value: &Value) -> Option<Self>;
}

impl StyleProperty for Color {
    const DESCRIPTION: &str = "a color";
    const INTERPOLATES: bool = true;
    fn from_json(value: &Value) -> Option<Self> {
        parse_css_color(value.as_str()?)
    }
}

impl StyleProperty for f32 {
    const DESCRIPTION: &str = "a number";
    const INTERPOLATES: bool = true;
    fn from_json(value: &Value) -> Option<Self> {
        value.as_f64().map(|number| number as f32)
    }
}

impl StyleProperty for String {
    const DESCRIPTION: &str = "a string";
    const INTERPOLATES: bool = false;
    fn from_json(value: &Value) -> Option<Self> {
        value.as_str().map(str::to_string)
    }
}

impl StyleProperty for Vec<f32> {
    const DESCRIPTION: &str = "an array of numbers";
    const INTERPOLATES: bool = false;
    fn from_json(value: &Value) -> Option<Self> {
        value.as_array()?.iter().map(f32::from_json).collect()
    }
}

impl StyleProperty for Vec<String> {
    const DESCRIPTION: &str = "an array of strings";
    const INTERPOLATES: bool = false;
    fn from_json(value: &Value) -> Option<Self> {
        value.as_array()?.iter().map(String::from_json).collect()
    }
}

fn style_value<T: StyleProperty>(
    block: &Map<String, Value>,
    name: &str,
) -> Result<Option<StyleValue<T>>, ExpressionError> {
    let Some(value) = block.get(name) else {
        return Ok(None);
    };
    if let Some(constant) = T::from_json(value) {
        return Ok(Some(StyleValue::Literal(constant)));
    }
    let expression = match value {
        Value::Null => return Ok(None),
        Value::Array(_) => parse_expression(value),
        Value::Object(function) => parse_zoom_function(function, T::INTERPOLATES),
        _ => Err(ExpressionError(format!(
            "{value} is not {}",
            T::DESCRIPTION
        ))),
    };
    expression
        .map(|expression| Some(StyleValue::Expression(expression)))
        .map_err(|error| in_property(name, error))
}

fn enum_name<'a>(
    block: &'a Map<String, Value>,
    name: &str,
) -> Result<Option<&'a str>, ExpressionError> {
    match block.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value)),
        Some(value) => Err(ExpressionError(format!(
            "{name}: {value} is not a constant string"
        ))),
    }
}

fn icon_offset(layout: &Map<String, Value>) -> Result<Option<[f32; 2]>, ExpressionError> {
    let Some(value) = layout.get("icon-offset") else {
        return Ok(None);
    };
    match Vec::<f32>::from_json(value).as_deref() {
        Some([x, y]) => Ok(Some([*x, *y])),
        _ => Err(ExpressionError(format!(
            "icon-offset: {value} is not two constant numbers"
        ))),
    }
}

fn parse_line_cap(s: &str) -> LineCap {
    match s {
        "round" => LineCap::Round,
        "square" => LineCap::Square,
        _ => LineCap::Butt,
    }
}

fn parse_line_join(s: &str) -> LineJoin {
    match s {
        "round" => LineJoin::Round,
        "bevel" => LineJoin::Bevel,
        _ => LineJoin::Miter,
    }
}

fn parse_icon_anchor(s: &str) -> IconAnchor {
    match s {
        "left" => IconAnchor::Left,
        "right" => IconAnchor::Right,
        "top" => IconAnchor::Top,
        "bottom" => IconAnchor::Bottom,
        "top-left" => IconAnchor::TopLeft,
        "top-right" => IconAnchor::TopRight,
        "bottom-left" => IconAnchor::BottomLeft,
        "bottom-right" => IconAnchor::BottomRight,
        _ => IconAnchor::Center,
    }
}

pub fn parse_css_color(text: &str) -> Option<Color> {
    let color::Rgba8 { r, g, b, a } = color::parse_color(text.trim())
        .ok()?
        .to_alpha_color::<color::Srgb>()
        .to_rgba8();
    Some(Color::rgba(r, g, b, a))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_hex_colors() {
        assert_eq!(parse_css_color("#ff0000"), Some(Color::rgb(255, 0, 0)));
        assert_eq!(
            parse_css_color("#00ff0080"),
            Some(Color::rgba(0, 255, 0, 128))
        );
        assert_eq!(parse_css_color("#fff"), Some(Color::rgb(255, 255, 255)));
        assert_eq!(parse_css_color("#\u{e9}1"), None);
    }

    #[test]
    fn parse_named_colors() {
        assert_eq!(parse_css_color("red"), Some(Color::rgb(255, 0, 0)));
        assert_eq!(
            parse_css_color("transparent"),
            Some(Color::rgba(0, 0, 0, 0))
        );
    }

    #[test]
    fn parse_rgb_rgba() {
        assert_eq!(
            parse_css_color("rgb(128, 64, 32)"),
            Some(Color::rgb(128, 64, 32))
        );
        assert_eq!(
            parse_css_color("rgba(255, 0, 0, 0.5)"),
            Some(Color::rgba(255, 0, 0, 128))
        );
    }

    #[test]
    fn parse_minimal_style() {
        let json = r##"{
            "name": "test-style",
            "layers": [
                {
                    "id": "points",
                    "type": "circle",
                    "source": "my-source",
                    "paint": {
                        "circle-color": "#ff0000",
                        "circle-radius": 5.0
                    },
                    "layout": {}
                }
            ]
        }"##;
        let style = parse_style(json).unwrap();
        assert_eq!(style.name, "test-style");
        assert_eq!(style.layers.len(), 1);
        assert_eq!(style.layers[0].id, "points");
        assert_eq!(
            style.layers[0].fill_color,
            Some(StyleValue::Literal(Color::rgb(255, 0, 0)))
        );
        assert_eq!(style.layers[0].point_radius, Some(StyleValue::Literal(5.0)));
    }

    #[test]
    fn parse_multi_layer_style() {
        let json = r##"{
            "layers": [
                {
                    "id": "fill-layer",
                    "type": "fill",
                    "source": "my-source",
                    "paint": { "fill-color": "blue" }
                },
                {
                    "id": "line-layer",
                    "type": "line",
                    "source": "my-source",
                    "paint": { "line-color": "#00ff00", "line-width": 2.0 }
                },
                {
                    "id": "label-layer",
                    "type": "symbol",
                    "source": "my-source",
                    "paint": { "text-color": "white" },
                    "layout": { "text-field": "{name}", "text-size": 14.0 }
                }
            ]
        }"##;
        let style = parse_style(json).unwrap();
        assert_eq!(style.name, "untitled");
        assert_eq!(style.layers.len(), 3);
        assert_eq!(
            style.layers[1].stroke_color,
            Some(StyleValue::Literal(Color::rgb(0, 255, 0)))
        );
        assert_eq!(style.layers[1].stroke_width, Some(StyleValue::Literal(2.0)));
        assert_eq!(
            style.layers[2].text_field,
            Some(StyleValue::Literal("{name}".to_string()))
        );
        assert_eq!(style.layers[2].font_size, Some(StyleValue::Literal(14.0)));
    }

    #[test]
    fn parse_icon_placement_properties() {
        let json = r##"{
            "layers": [
                {
                    "id": "pins",
                    "type": "symbol",
                    "source": "my-source",
                    "layout": {
                        "icon-image": "pin",
                        "icon-size": 2.0,
                        "icon-rotate": 45.0,
                        "icon-anchor": "bottom-left",
                        "icon-offset": [3.0, -4.0]
                    }
                }
            ]
        }"##;
        let style = parse_style(json).unwrap();
        let layer = &style.layers[0];
        assert_eq!(
            layer.icon_image,
            Some(StyleValue::Literal("pin".to_string()))
        );
        assert_eq!(layer.icon_size, Some(StyleValue::Literal(2.0)));
        assert_eq!(layer.icon_rotate, Some(StyleValue::Literal(45.0)));
        assert_eq!(layer.icon_anchor, IconAnchor::BottomLeft);
        assert_eq!(layer.icon_offset, Some([3.0, -4.0]));
    }

    #[test]
    fn parse_icon_rotate_expression() {
        let json = r##"{
            "layers": [
                {
                    "id": "pins",
                    "type": "symbol",
                    "source": "my-source",
                    "layout": {
                        "icon-image": "pin",
                        "icon-rotate": ["get", "heading"]
                    }
                }
            ]
        }"##;
        let style = parse_style(json).unwrap();
        assert!(matches!(
            style.layers[0].icon_rotate,
            Some(StyleValue::Expression(_))
        ));
    }

    #[test]
    fn icon_placement_defaults() {
        let json = r##"{
            "layers": [
                { "id": "pins", "type": "symbol", "source": "my-source", "layout": { "icon-image": "pin" } }
            ]
        }"##;
        let style = parse_style(json).unwrap();
        let layer = &style.layers[0];
        assert_eq!(layer.icon_rotate, None);
        assert_eq!(layer.icon_anchor, IconAnchor::Center);
        assert_eq!(layer.icon_offset, None);
    }

    #[test]
    fn unknown_icon_anchor_falls_back_to_center() {
        assert_eq!(parse_icon_anchor("nonsense"), IconAnchor::Center);
        assert_eq!(parse_icon_anchor("top-right"), IconAnchor::TopRight);
    }

    fn error_of(layer: &str) -> String {
        parse_style(&format!(r#"{{"layers": [{layer}]}}"#))
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn what_cannot_be_drawn_is_an_error_with_the_layer_id() {
        let filtered = |filter: &str| {
            error_of(&format!(
                r#"{{"id": "roads", "type": "line", "source": "map", "filter": {filter}}}"#
            ))
        };
        for (error, reason) in [
            (filtered(r#"["within", {}]"#), "within"),
            (filtered(r#"["==", "$id", 7]"#), "$id"),
            (filtered(r#"["==", ["id"], 7]"#), "\"id\""),
            (filtered(r#"["near", "kind", "highway"]"#), "near"),
            (
                filtered(r#"["all", ["==", ["get", "a"], 1], ["==", "kind", "rail"]]"#),
                "two constants",
            ),
            (
                error_of(
                    r#"{"id": "roads", "type": "line", "source": "map",
                        "paint": {"line-width": ["*", 2, ["accumulated"]]}}"#,
                ),
                "line-width: expression operator \"accumulated\"",
            ),
            (
                error_of(
                    r#"{"id": "roads", "type": "line", "source": "map",
                        "paint": {"line-color": "no such color"}}"#,
                ),
                "no such color",
            ),
            (
                error_of(r#"{"id": "roads", "type": "raster", "source": "map"}"#),
                "raster",
            ),
            (error_of(r#"{"id": "roads", "source": "map"}"#), "no type"),
            (error_of(r#"{"id": "roads", "type": "line"}"#), "no source"),
        ] {
            assert!(error.starts_with("layer \"roads\": "), "{error}");
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn stop_functions_follow_the_zoom() {
        let style = parse_style(
            r##"{"layers": [{
                "id": "roads", "type": "line", "source": "map",
                "paint": {
                    "line-width": {"base": 2, "stops": [[5, 0], [15, 1023]]},
                    "line-color": {"stops": [[0, "#000"], [10, "#fff"]]},
                    "line-dasharray": {"stops": [[0, [1, 0]], [10, [2, 1]]]}
                }
            }]}"##,
        )
        .unwrap();
        let layer = &style.layers[0];
        let properties = std::collections::HashMap::new();
        let at = |zoom| EvalContext {
            properties: &properties,
            zoom,
            geometry_type: "LineString",
        };
        let width = layer.stroke_width.as_ref().unwrap();
        assert_eq!(width.resolve(&at(2.0)), Some(0.0));
        // 1023 * (2^5 - 1) / (2^10 - 1)
        assert_eq!(width.resolve(&at(10.0)), Some(31.0));
        assert_eq!(
            layer.stroke_color.as_ref().unwrap().resolve(&at(5.0)),
            Some(Color::rgb(128, 128, 128))
        );
        let dashes = layer.line_dasharray.as_ref().unwrap();
        assert_eq!(dashes.resolve(&at(9.9)), Some(vec![1.0, 0.0]));
        assert_eq!(dashes.resolve(&at(10.0)), Some(vec![2.0, 1.0]));
    }

    #[test]
    fn a_layer_draws_from_its_min_zoom_up_to_its_max_zoom() {
        let layer = Layer {
            min_zoom: Some(5.0),
            max_zoom: Some(12.0),
            ..Layer::new("roads", LayerType::Line)
        };
        let drawn = [4.9, 5.0, 11.9, 12.0].map(|zoom| layer.draws_at_zoom(zoom));
        assert_eq!(drawn, [false, true, true, false]);
        let hidden = Layer {
            visible: false,
            ..layer
        };
        assert!(!hidden.draws_at_zoom(5.0));
    }

    #[test]
    fn only_source_is_an_error_when_the_layers_name_two() {
        let style = parse_style(
            r#"{"layers": [
                {"id": "a", "type": "line", "source": "streets"},
                {"id": "b", "type": "line", "source": "streets"},
                {"id": "c", "type": "line", "source": "terrain"}
            ]}"#,
        )
        .unwrap();
        let error = style.only_source().unwrap_err().to_string();
        assert!(error.contains("streets, terrain"), "{error}");
    }

    #[test]
    fn invalid_json() {
        assert!(parse_style("not json").is_err());
    }
}
