use crate::Color;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct ExpressionError(pub String);

/// Runtime value produced by expression evaluation.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprValue {
    Number(f64),
    String(String),
    Boolean(bool),
    Color(Color),
    Array(Vec<ExprValue>),
    Null,
}

impl ExprValue {
    pub fn as_number(&self) -> Option<f64> {
        match self {
            ExprValue::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_string(&self) -> Option<&str> {
        match self {
            ExprValue::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[ExprValue]> {
        match self {
            ExprValue::Array(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            ExprValue::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_color(&self) -> Option<Color> {
        match self {
            ExprValue::Color(c) => Some(*c),
            ExprValue::String(s) => crate::parse_css_color(s),
            _ => None,
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            ExprValue::Null => false,
            ExprValue::Boolean(b) => *b,
            ExprValue::Number(n) => *n != 0.0,
            ExprValue::String(s) => !s.is_empty(),
            ExprValue::Array(a) => !a.is_empty(),
            ExprValue::Color(_) => true,
        }
    }
}

pub trait FeatureProperties {
    fn property(&self, name: &str) -> Option<ExprValue>;
}

impl FeatureProperties for HashMap<String, PropertyValue> {
    fn property(&self, name: &str) -> Option<ExprValue> {
        self.get(name).map(PropertyValue::to_expr_value)
    }
}

impl FeatureProperties for () {
    fn property(&self, _name: &str) -> Option<ExprValue> {
        None
    }
}

/// Context passed to expression evaluation.
pub struct EvalContext<'a> {
    pub properties: &'a dyn FeatureProperties,
    pub zoom: f64,
    pub geometry_type: &'a str,
}

impl EvalContext<'static> {
    pub fn without_feature(zoom: f64) -> Self {
        Self {
            properties: &(),
            zoom,
            geometry_type: "",
        }
    }
}

/// Property values from features (mirrors jung-core's PropertyValue).
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyValue {
    String(String),
    Number(f64),
    Integer(i64),
    Boolean(bool),
    Null,
}

impl PropertyValue {
    /// Read one JSON member, as a GeoJSON `properties` object holds it. `None`
    /// for arrays and objects, which no expression or `{token}` can use.
    pub fn from_json(value: &Value) -> Option<Self> {
        match value {
            Value::String(s) => Some(PropertyValue::String(s.clone())),
            Value::Number(n) => n
                .as_i64()
                .map(PropertyValue::Integer)
                .or_else(|| n.as_f64().map(PropertyValue::Number)),
            Value::Bool(b) => Some(PropertyValue::Boolean(*b)),
            Value::Null => Some(PropertyValue::Null),
            Value::Array(_) | Value::Object(_) => None,
        }
    }

    fn to_expr_value(&self) -> ExprValue {
        match self {
            PropertyValue::String(s) => ExprValue::String(s.clone()),
            PropertyValue::Number(n) => ExprValue::Number(*n),
            PropertyValue::Integer(i) => ExprValue::Number(*i as f64),
            PropertyValue::Boolean(b) => ExprValue::Boolean(*b),
            PropertyValue::Null => ExprValue::Null,
        }
    }
}

/// Read a JSON object as a feature's properties, the way a GeoJSON
/// `"properties"` member holds them. Members `PropertyValue::from_json` cannot
/// represent are left out, and anything that is not an object gives an empty map.
pub fn properties_from_json(object: &Value) -> HashMap<String, PropertyValue> {
    let Some(members) = object.as_object() else {
        return HashMap::new();
    };
    members
        .iter()
        .filter_map(|(key, value)| Some((key.clone(), PropertyValue::from_json(value)?)))
        .collect()
}

/// A style value that is either a literal or a data-driven expression.
#[derive(Debug, Clone, PartialEq)]
pub enum StyleValue<T> {
    Literal(T),
    Expression(Expression),
}

impl StyleValue<Color> {
    pub fn resolve(&self, ctx: &EvalContext) -> Option<Color> {
        match self {
            StyleValue::Literal(c) => Some(*c),
            StyleValue::Expression(expr) => evaluate(expr, ctx).as_color(),
        }
    }
}

impl StyleValue<f32> {
    pub fn resolve(&self, ctx: &EvalContext) -> Option<f32> {
        match self {
            StyleValue::Literal(v) => Some(*v),
            StyleValue::Expression(expr) => evaluate(expr, ctx).as_number().map(|n| n as f32),
        }
    }
}

impl StyleValue<String> {
    pub fn resolve(&self, ctx: &EvalContext) -> Option<String> {
        match self {
            StyleValue::Literal(s) => Some(s.clone()),
            StyleValue::Expression(expr) => evaluate(expr, ctx).as_string().map(|s| s.to_string()),
        }
    }
}

impl StyleValue<Vec<f32>> {
    pub fn resolve(&self, ctx: &EvalContext) -> Option<Vec<f32>> {
        match self {
            StyleValue::Literal(numbers) => Some(numbers.clone()),
            StyleValue::Expression(expr) => evaluate(expr, ctx)
                .as_array()?
                .iter()
                .map(|entry| entry.as_number().map(|number| number as f32))
                .collect(),
        }
    }
}

impl StyleValue<Vec<String>> {
    pub fn resolve(&self, ctx: &EvalContext) -> Option<Vec<String>> {
        match self {
            StyleValue::Literal(strings) => Some(strings.clone()),
            StyleValue::Expression(expr) => evaluate(expr, ctx)
                .as_array()?
                .iter()
                .map(|entry| entry.as_string().map(str::to_string))
                .collect(),
        }
    }
}

pub fn resolve_color(value: &Option<StyleValue<Color>>, ctx: &EvalContext) -> Option<Color> {
    value
        .as_ref()
        .and_then(|style_value| style_value.resolve(ctx))
}

pub fn resolve_f32(value: &Option<StyleValue<f32>>, ctx: &EvalContext) -> Option<f32> {
    value
        .as_ref()
        .and_then(|style_value| style_value.resolve(ctx))
}

/// Expression AST node — Mapbox GL expression specification.
#[derive(Debug, Clone, PartialEq)]
pub enum Expression {
    // Literals
    Literal(ExprValue),

    // Data access
    Get(String),
    Has(String),
    GeometryType,

    // Zoom
    Zoom,

    // Comparison
    Eq(Box<Expression>, Box<Expression>),
    Neq(Box<Expression>, Box<Expression>),
    Gt(Box<Expression>, Box<Expression>),
    Gte(Box<Expression>, Box<Expression>),
    Lt(Box<Expression>, Box<Expression>),
    Lte(Box<Expression>, Box<Expression>),

    In(Box<Expression>, Box<Expression>),

    // Logical
    All(Vec<Expression>),
    Any(Vec<Expression>),
    Not(Box<Expression>),

    // Math
    Add(Vec<Expression>),
    Mul(Vec<Expression>),
    Sub(Box<Expression>, Box<Expression>),
    Div(Box<Expression>, Box<Expression>),
    Mod(Box<Expression>, Box<Expression>),
    Min(Vec<Expression>),
    Max(Vec<Expression>),
    Abs(Box<Expression>),
    Floor(Box<Expression>),
    Ceil(Box<Expression>),
    Round(Box<Expression>),

    // String
    Concat(Vec<Expression>),
    Upcase(Box<Expression>),
    Downcase(Box<Expression>),
    Length(Box<Expression>),
    IsSupportedScript(Box<Expression>),

    // Control flow
    Case(Vec<(Expression, Expression)>, Box<Expression>),
    Match {
        input: Box<Expression>,
        cases: Vec<(ExprValue, Expression)>,
        fallback: Box<Expression>,
    },
    Coalesce(Vec<Expression>),

    // Interpolation
    Interpolate {
        interpolation: Interpolation,
        input: Box<Expression>,
        stops: Vec<(f64, Expression)>,
    },

    // Step function
    Step {
        input: Box<Expression>,
        default: Box<Expression>,
        stops: Vec<(f64, Expression)>,
    },

    // Type conversion
    ToNumber(Box<Expression>),
    ToString(Box<Expression>),
    ToBoolean(Box<Expression>),
    ToColor(Box<Expression>),
}

/// Interpolation method for interpolate expressions.
#[derive(Debug, Clone, PartialEq)]
pub enum Interpolation {
    Linear,
    Exponential(f64),
    CubicBezier(f64, f64, f64, f64),
}

/// Evaluate an expression in the given context.
pub fn evaluate(expr: &Expression, ctx: &EvalContext) -> ExprValue {
    match expr {
        Expression::Literal(v) => v.clone(),

        Expression::Get(key) => ctx.properties.property(key).unwrap_or(ExprValue::Null),

        Expression::Has(key) => ExprValue::Boolean(ctx.properties.property(key).is_some()),

        Expression::GeometryType => ExprValue::String(ctx.geometry_type.to_string()),

        Expression::Zoom => ExprValue::Number(ctx.zoom),

        // Comparison operators
        Expression::Eq(a, b) => {
            ExprValue::Boolean(evaluate_operand(a, ctx) == evaluate_operand(b, ctx))
        }
        Expression::Neq(a, b) => {
            ExprValue::Boolean(evaluate_operand(a, ctx) != evaluate_operand(b, ctx))
        }
        Expression::Gt(a, b) => {
            let (va, vb) = (evaluate_operand(a, ctx), evaluate_operand(b, ctx));
            ExprValue::Boolean(compare_values(&va, &vb) == Some(std::cmp::Ordering::Greater))
        }
        Expression::Gte(a, b) => {
            let (va, vb) = (evaluate_operand(a, ctx), evaluate_operand(b, ctx));
            ExprValue::Boolean(matches!(
                compare_values(&va, &vb),
                Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
            ))
        }
        Expression::Lt(a, b) => {
            let (va, vb) = (evaluate_operand(a, ctx), evaluate_operand(b, ctx));
            ExprValue::Boolean(compare_values(&va, &vb) == Some(std::cmp::Ordering::Less))
        }
        Expression::Lte(a, b) => {
            let (va, vb) = (evaluate_operand(a, ctx), evaluate_operand(b, ctx));
            ExprValue::Boolean(matches!(
                compare_values(&va, &vb),
                Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
            ))
        }

        Expression::In(needle, haystack) => {
            let needle = evaluate_operand(needle, ctx);
            ExprValue::Boolean(match evaluate_operand(haystack, ctx).as_ref() {
                ExprValue::Array(entries) => entries.contains(&needle),
                ExprValue::String(text) => {
                    needle.as_string().is_some_and(|part| text.contains(part))
                }
                _ => false,
            })
        }

        // Logical
        Expression::All(exprs) => {
            ExprValue::Boolean(exprs.iter().all(|e| evaluate(e, ctx).is_truthy()))
        }
        Expression::Any(exprs) => {
            ExprValue::Boolean(exprs.iter().any(|e| evaluate(e, ctx).is_truthy()))
        }
        Expression::Not(e) => ExprValue::Boolean(!evaluate(e, ctx).is_truthy()),

        // Math
        Expression::Add(exprs) => {
            let sum: f64 = exprs
                .iter()
                .filter_map(|e| evaluate(e, ctx).as_number())
                .sum();
            ExprValue::Number(sum)
        }
        Expression::Mul(exprs) => {
            let product: f64 = exprs
                .iter()
                .filter_map(|e| evaluate(e, ctx).as_number())
                .product();
            ExprValue::Number(product)
        }
        Expression::Sub(a, b) => {
            let va = evaluate(a, ctx).as_number().unwrap_or(0.0);
            let vb = evaluate(b, ctx).as_number().unwrap_or(0.0);
            ExprValue::Number(va - vb)
        }
        Expression::Div(a, b) => {
            let va = evaluate(a, ctx).as_number().unwrap_or(0.0);
            let vb = evaluate(b, ctx).as_number().unwrap_or(1.0);
            if vb == 0.0 {
                ExprValue::Number(0.0)
            } else {
                ExprValue::Number(va / vb)
            }
        }
        Expression::Mod(a, b) => {
            let va = evaluate(a, ctx).as_number().unwrap_or(0.0);
            let vb = evaluate(b, ctx).as_number().unwrap_or(1.0);
            if vb == 0.0 {
                ExprValue::Number(0.0)
            } else {
                ExprValue::Number(va % vb)
            }
        }
        Expression::Min(exprs) => {
            let min = exprs
                .iter()
                .filter_map(|e| evaluate(e, ctx).as_number())
                .fold(f64::INFINITY, f64::min);
            ExprValue::Number(min)
        }
        Expression::Max(exprs) => {
            let max = exprs
                .iter()
                .filter_map(|e| evaluate(e, ctx).as_number())
                .fold(f64::NEG_INFINITY, f64::max);
            ExprValue::Number(max)
        }
        Expression::Abs(e) => ExprValue::Number(evaluate(e, ctx).as_number().unwrap_or(0.0).abs()),
        Expression::Floor(e) => {
            ExprValue::Number(evaluate(e, ctx).as_number().unwrap_or(0.0).floor())
        }
        Expression::Ceil(e) => {
            ExprValue::Number(evaluate(e, ctx).as_number().unwrap_or(0.0).ceil())
        }
        Expression::Round(e) => {
            ExprValue::Number(evaluate(e, ctx).as_number().unwrap_or(0.0).round())
        }

        // String
        Expression::Concat(exprs) => {
            let s: String = exprs
                .iter()
                .map(|e| value_to_string(&evaluate(e, ctx)))
                .collect();
            ExprValue::String(s)
        }
        Expression::Upcase(e) => {
            ExprValue::String(value_to_string(&evaluate(e, ctx)).to_uppercase())
        }
        Expression::Downcase(e) => {
            ExprValue::String(value_to_string(&evaluate(e, ctx)).to_lowercase())
        }
        Expression::Length(e) => match evaluate_operand(e, ctx).as_ref() {
            ExprValue::String(text) => ExprValue::Number(text.chars().count() as f64),
            ExprValue::Array(entries) => ExprValue::Number(entries.len() as f64),
            _ => ExprValue::Null,
        },
        Expression::IsSupportedScript(e) => ExprValue::Boolean(
            !value_to_string(&evaluate_operand(e, ctx))
                .chars()
                .any(needs_text_shaping),
        ),

        // Control flow
        Expression::Case(branches, fallback) => {
            for (condition, result) in branches {
                if evaluate(condition, ctx).is_truthy() {
                    return evaluate(result, ctx);
                }
            }
            evaluate(fallback, ctx)
        }
        Expression::Match {
            input,
            cases,
            fallback,
        } => {
            let input_val = evaluate_operand(input, ctx);
            for (match_val, result) in cases {
                if *input_val == *match_val {
                    return evaluate(result, ctx);
                }
            }
            evaluate(fallback, ctx)
        }
        Expression::Coalesce(exprs) => {
            for e in exprs {
                let val = evaluate(e, ctx);
                if val != ExprValue::Null {
                    return val;
                }
            }
            ExprValue::Null
        }

        // Interpolation
        Expression::Interpolate {
            interpolation,
            input,
            stops,
        } => {
            let input_val = evaluate(input, ctx).as_number().unwrap_or(0.0);
            interpolate_stops(interpolation, input_val, stops, ctx)
        }

        // Step
        Expression::Step {
            input,
            default,
            stops,
        } => {
            let input_val = evaluate(input, ctx).as_number().unwrap_or(0.0);
            step_stops(input_val, default, stops, ctx)
        }

        // Type conversion
        Expression::ToNumber(e) => {
            let val = evaluate(e, ctx);
            match val {
                ExprValue::Number(_) => val,
                ExprValue::String(ref s) => ExprValue::Number(s.parse::<f64>().unwrap_or(0.0)),
                ExprValue::Boolean(b) => ExprValue::Number(if b { 1.0 } else { 0.0 }),
                _ => ExprValue::Number(0.0),
            }
        }
        Expression::ToString(e) => ExprValue::String(value_to_string(&evaluate(e, ctx))),
        Expression::ToBoolean(e) => ExprValue::Boolean(evaluate(e, ctx).is_truthy()),
        Expression::ToColor(e) => evaluate(e, ctx)
            .as_color()
            .map_or(ExprValue::Null, ExprValue::Color),
    }
}

fn evaluate_operand<'a>(expr: &'a Expression, ctx: &EvalContext) -> Cow<'a, ExprValue> {
    match expr {
        Expression::Literal(value) => Cow::Borrowed(value),
        _ => Cow::Owned(evaluate(expr, ctx)),
    }
}

const SHAPED_SCRIPTS: [std::ops::RangeInclusive<char>; 6] = [
    // unicode has the right-to-left scripts in these three ranges
    '\u{0590}'..='\u{08FF}',
    '\u{FB1D}'..='\u{FDFF}',
    '\u{FE70}'..='\u{FEFF}',
    // unicode has the indic, tibetan, myanmar and khmer scripts here
    '\u{0900}'..='\u{0DFF}',
    '\u{0F00}'..='\u{109F}',
    '\u{1780}'..='\u{17FF}',
];

fn needs_text_shaping(character: char) -> bool {
    SHAPED_SCRIPTS
        .iter()
        .any(|script| script.contains(&character))
}

fn compare_values(a: &ExprValue, b: &ExprValue) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (ExprValue::Number(a), ExprValue::Number(b)) => a.partial_cmp(b),
        (ExprValue::String(a), ExprValue::String(b)) => Some(a.cmp(b)),
        _ => None,
    }
}

fn value_to_string(val: &ExprValue) -> String {
    match val {
        ExprValue::String(s) => s.clone(),
        ExprValue::Number(n) => n.to_string(),
        ExprValue::Boolean(b) => b.to_string(),
        ExprValue::Null => String::new(),
        ExprValue::Color(c) => format!("rgba({},{},{},{})", c.r, c.g, c.b, c.a),
        ExprValue::Array(_) => "[array]".to_string(),
    }
}

fn interpolate_stops(
    interpolation: &Interpolation,
    input: f64,
    stops: &[(f64, Expression)],
    ctx: &EvalContext,
) -> ExprValue {
    if stops.is_empty() {
        return ExprValue::Null;
    }

    // Below first stop
    if input <= stops[0].0 {
        return evaluate(&stops[0].1, ctx);
    }

    // Above last stop
    if input >= stops[stops.len() - 1].0 {
        return evaluate(&stops[stops.len() - 1].1, ctx);
    }

    // Find the two stops to interpolate between
    for i in 0..stops.len() - 1 {
        if input >= stops[i].0 && input < stops[i + 1].0 {
            let t = apply_interpolation(
                interpolation,
                input - stops[i].0,
                stops[i + 1].0 - stops[i].0,
            );

            let v0 = evaluate(&stops[i].1, ctx);
            let v1 = evaluate(&stops[i + 1].1, ctx);

            return interpolate_values(&v0, &v1, t);
        }
    }

    ExprValue::Null
}

fn apply_interpolation(interpolation: &Interpolation, progress: f64, stop_distance: f64) -> f64 {
    let t = progress / stop_distance;
    match interpolation {
        Interpolation::Linear => t,
        Interpolation::Exponential(base) => {
            if (*base - 1.0).abs() < 1e-6 {
                t
            } else {
                (base.powf(progress) - 1.0) / (base.powf(stop_distance) - 1.0)
            }
        }
        Interpolation::CubicBezier(x1, y1, x2, y2) => cubic_bezier_at(t, *x1, *y1, *x2, *y2),
    }
}

fn interpolate_values(a: &ExprValue, b: &ExprValue, t: f64) -> ExprValue {
    if let (Some(a), Some(b)) = (a.as_number(), b.as_number()) {
        return ExprValue::Number(a + (b - a) * t);
    }
    if let (Some(a), Some(b)) = (a.as_color(), b.as_color()) {
        return ExprValue::Color(Color::rgba(
            lerp_u8(a.r, b.r, t),
            lerp_u8(a.g, b.g, t),
            lerp_u8(a.b, b.b, t),
            lerp_u8(a.a, b.a, t),
        ));
    }
    // Can't interpolate — return first value
    a.clone()
}

fn lerp_u8(a: u8, b: u8, t: f64) -> u8 {
    (a as f64 + (b as f64 - a as f64) * t).round() as u8
}

fn step_stops(
    input: f64,
    default: &Expression,
    stops: &[(f64, Expression)],
    ctx: &EvalContext,
) -> ExprValue {
    if stops.is_empty() {
        return evaluate(default, ctx);
    }

    // Below first stop → use default
    if input < stops[0].0 {
        return evaluate(default, ctx);
    }

    // Find the last stop <= input
    let mut result = default;
    for (threshold, expr) in stops {
        if input >= *threshold {
            result = expr;
        } else {
            break;
        }
    }
    evaluate(result, ctx)
}

/// Approximate cubic bezier evaluation for interpolation easing.
fn cubic_bezier_at(t: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    // Newton-Raphson to find parameter for x, then evaluate y
    let mut guess = t;
    for _ in 0..8 {
        let x = bezier_component(guess, x1, x2) - t;
        let dx = bezier_derivative(guess, x1, x2);
        if dx.abs() < 1e-10 {
            break;
        }
        guess -= x / dx;
        guess = guess.clamp(0.0, 1.0);
    }
    bezier_component(guess, y1, y2)
}

fn bezier_component(t: f64, p1: f64, p2: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    3.0 * (1.0 - t) * (1.0 - t) * t * p1 + 3.0 * (1.0 - t) * t2 * p2 + t3
}

fn bezier_derivative(t: f64, p1: f64, p2: f64) -> f64 {
    let t2 = t * t;
    3.0 * (1.0 - t) * (1.0 - t) * p1 + 6.0 * (1.0 - t) * t * (p2 - p1) + 3.0 * t2 * (1.0 - p2)
}

/// Parse a JSON value into an Expression.
pub fn parse_expression(value: &Value) -> Result<Expression, ExpressionError> {
    match value {
        Value::Array(arr) => parse_array_expression(arr),
        _ => Ok(Expression::Literal(literal_value(value)?)),
    }
}

fn parse_array_expression(arr: &[Value]) -> Result<Expression, ExpressionError> {
    let op = arr
        .first()
        .and_then(Value::as_str)
        .ok_or_else(|| ExpressionError(format!("{} has no operator", json_text(arr))))?;

    Ok(match op {
        "get" => Expression::Get(property_name(arr)?),
        "has" => Expression::Has(property_name(arr)?),
        "geometry-type" => {
            let [] = arguments(arr)?;
            Expression::GeometryType
        }
        "zoom" => {
            let [] = arguments(arr)?;
            Expression::Zoom
        }

        "==" => {
            let [a, b] = operands(arr)?;
            Expression::Eq(a, b)
        }
        "!=" => {
            let [a, b] = operands(arr)?;
            Expression::Neq(a, b)
        }
        ">" => {
            let [a, b] = operands(arr)?;
            Expression::Gt(a, b)
        }
        ">=" => {
            let [a, b] = operands(arr)?;
            Expression::Gte(a, b)
        }
        "<" => {
            let [a, b] = operands(arr)?;
            Expression::Lt(a, b)
        }
        "<=" => {
            let [a, b] = operands(arr)?;
            Expression::Lte(a, b)
        }
        "in" => {
            let [needle, haystack] = operands(arr)?;
            Expression::In(needle, haystack)
        }

        "all" => Expression::All(all_arguments(arr)?),
        "any" => Expression::Any(all_arguments(arr)?),
        "!" => {
            let [e] = arguments(arr)?;
            Expression::Not(e)
        }

        "+" => Expression::Add(all_arguments(arr)?),
        "*" => Expression::Mul(all_arguments(arr)?),
        "-" if arr.len() == 2 => {
            let [e] = arguments(arr)?;
            Expression::Sub(Box::new(Expression::Literal(ExprValue::Number(0.0))), e)
        }
        "-" => {
            let [a, b] = arguments(arr)?;
            Expression::Sub(a, b)
        }
        "/" => {
            let [a, b] = arguments(arr)?;
            Expression::Div(a, b)
        }
        "%" => {
            let [a, b] = arguments(arr)?;
            Expression::Mod(a, b)
        }
        "min" => Expression::Min(all_arguments(arr)?),
        "max" => Expression::Max(all_arguments(arr)?),
        "abs" => {
            let [e] = arguments(arr)?;
            Expression::Abs(e)
        }
        "floor" => {
            let [e] = arguments(arr)?;
            Expression::Floor(e)
        }
        "ceil" => {
            let [e] = arguments(arr)?;
            Expression::Ceil(e)
        }
        "round" => {
            let [e] = arguments(arr)?;
            Expression::Round(e)
        }

        "concat" => Expression::Concat(all_arguments(arr)?),
        // mapbox gl puts a font, scale or color object after each text section
        "format" => Expression::Concat(
            arr[1..]
                .iter()
                .filter(|section| !section.is_object())
                .map(parse_expression)
                .collect::<Result<_, _>>()?,
        ),
        "upcase" => {
            let [e] = arguments(arr)?;
            Expression::Upcase(e)
        }
        "downcase" => {
            let [e] = arguments(arr)?;
            Expression::Downcase(e)
        }
        "length" => {
            let [e] = arguments(arr)?;
            Expression::Length(e)
        }
        "is-supported-script" => {
            let [e] = arguments(arr)?;
            Expression::IsSupportedScript(e)
        }

        "case" => parse_case_expression(arr)?,
        "match" => parse_match_expression(arr)?,
        "coalesce" => Expression::Coalesce(all_arguments(arr)?),

        "interpolate" => parse_interpolate_expression(arr)?,
        "step" => parse_step_expression(arr)?,

        "to-number" | "number" => {
            let [e] = arguments(arr)?;
            Expression::ToNumber(e)
        }
        "to-string" | "string" => {
            let [e] = arguments(arr)?;
            Expression::ToString(e)
        }
        "to-boolean" | "boolean" => {
            let [e] = arguments(arr)?;
            Expression::ToBoolean(e)
        }
        "to-color" | "to-rgba" => {
            let [e] = arguments(arr)?;
            Expression::ToColor(e)
        }

        "literal" => match &arr[1..] {
            [Value::Array(entries)] => Expression::Literal(literal_array(entries)?),
            [value] => Expression::Literal(literal_value(value)?),
            _ => return Err(malformed(arr)),
        },

        _ => {
            return Err(ExpressionError(format!(
                "expression operator \"{op}\" is not supported"
            )));
        }
    })
}

fn json_text(arr: &[Value]) -> String {
    Value::Array(arr.to_vec()).to_string()
}

fn malformed(arr: &[Value]) -> ExpressionError {
    ExpressionError(format!("{} is malformed", json_text(arr)))
}

fn property_name(arr: &[Value]) -> Result<String, ExpressionError> {
    match &arr[1..] {
        [Value::String(name)] => Ok(name.clone()),
        _ => Err(malformed(arr)),
    }
}

fn all_arguments(arr: &[Value]) -> Result<Vec<Expression>, ExpressionError> {
    arr[1..].iter().map(parse_expression).collect()
}

fn arguments<const COUNT: usize>(
    arr: &[Value],
) -> Result<[Box<Expression>; COUNT], ExpressionError> {
    let parsed: Vec<Box<Expression>> = all_arguments(arr)?.into_iter().map(Box::new).collect();
    parsed.try_into().map_err(|parsed: Vec<_>| {
        ExpressionError(format!(
            "{} has {} arguments, not {COUNT}",
            json_text(arr),
            parsed.len()
        ))
    })
}

fn operands(arr: &[Value]) -> Result<[Box<Expression>; 2], ExpressionError> {
    // mapbox gl compares two constants in a legacy filter nested in an expression
    if arr.len() == 3 && !arr[1].is_array() && !arr[2].is_array() {
        return Err(ExpressionError(format!(
            "{} compares two constants, use [\"get\", property]",
            json_text(arr)
        )));
    }
    arguments(arr)
}

fn parse_case_expression(arr: &[Value]) -> Result<Expression, ExpressionError> {
    // ["case", cond1, result1, cond2, result2, ..., fallback]
    let [_, branches @ .., fallback] = arr else {
        return Err(malformed(arr));
    };
    let (branches, []) = branches.as_chunks::<2>() else {
        return Err(malformed(arr));
    };
    if branches.is_empty() {
        return Err(malformed(arr));
    }
    let branches = branches
        .iter()
        .map(|[condition, result]| Ok((parse_expression(condition)?, parse_expression(result)?)))
        .collect::<Result<_, ExpressionError>>()?;
    Ok(Expression::Case(
        branches,
        Box::new(parse_expression(fallback)?),
    ))
}

fn parse_match_expression(arr: &[Value]) -> Result<Expression, ExpressionError> {
    // ["match", input, label1, out1, label2, out2, ..., fallback]
    let [_, input, pairs @ .., fallback] = arr else {
        return Err(malformed(arr));
    };
    let (pairs, []) = pairs.as_chunks::<2>() else {
        return Err(malformed(arr));
    };
    if pairs.is_empty() {
        return Err(malformed(arr));
    }
    let mut cases = Vec::new();
    for [label, output] in pairs {
        let output = parse_expression(output)?;
        let labels = match label {
            Value::Array(labels) => labels.as_slice(),
            _ => std::slice::from_ref(label),
        };
        for label in labels {
            cases.push((literal_value(label)?, output.clone()));
        }
    }
    Ok(Expression::Match {
        input: Box::new(parse_expression(input)?),
        cases,
        fallback: Box::new(parse_expression(fallback)?),
    })
}

fn parse_interpolate_expression(arr: &[Value]) -> Result<Expression, ExpressionError> {
    // ["interpolate", interpolation, input, stop1, val1, stop2, val2, ...]
    let [_, interpolation, input, stops @ ..] = arr else {
        return Err(malformed(arr));
    };
    let stops = parse_stops(stops, arr)?;
    if stops.is_empty() {
        return Err(malformed(arr));
    }
    Ok(Expression::Interpolate {
        interpolation: parse_interpolation_type(interpolation)?,
        input: Box::new(parse_expression(input)?),
        stops,
    })
}

fn parse_step_expression(arr: &[Value]) -> Result<Expression, ExpressionError> {
    // ["step", input, default, stop1, val1, stop2, val2, ...]
    let [_, input, default, stops @ ..] = arr else {
        return Err(malformed(arr));
    };
    Ok(Expression::Step {
        input: Box::new(parse_expression(input)?),
        default: Box::new(parse_expression(default)?),
        stops: parse_stops(stops, arr)?,
    })
}

fn parse_stops(pairs: &[Value], arr: &[Value]) -> Result<Vec<(f64, Expression)>, ExpressionError> {
    let (pairs, []) = pairs.as_chunks::<2>() else {
        return Err(malformed(arr));
    };
    let stops = pairs
        .iter()
        .map(|[input, output]| {
            let input = input.as_f64().ok_or_else(|| malformed(arr))?;
            Ok((input, parse_expression(output)?))
        })
        .collect::<Result<Vec<_>, ExpressionError>>()?;
    require_ascending(&stops)?;
    Ok(stops)
}

fn require_ascending(stops: &[(f64, Expression)]) -> Result<(), ExpressionError> {
    if stops.is_sorted_by(|(a, _), (b, _)| a < b) {
        return Ok(());
    }
    let inputs: Vec<f64> = stops.iter().map(|(input, _)| *input).collect();
    Err(ExpressionError(format!(
        "stops {inputs:?} are not in ascending order"
    )))
}

fn parse_interpolation_type(value: &Value) -> Result<Interpolation, ExpressionError> {
    let parts = value.as_array().map(Vec::as_slice).unwrap_or_default();
    let numbers: Vec<f64> = parts.iter().skip(1).filter_map(Value::as_f64).collect();
    match (parts.first().and_then(Value::as_str), numbers.as_slice()) {
        (Some("linear"), []) => Ok(Interpolation::Linear),
        (Some("exponential"), [base]) => Ok(Interpolation::Exponential(*base)),
        (Some("cubic-bezier"), [x1, y1, x2, y2]) => {
            Ok(Interpolation::CubicBezier(*x1, *y1, *x2, *y2))
        }
        _ => Err(ExpressionError(format!(
            "interpolation {value} is not supported"
        ))),
    }
}

pub(crate) fn parse_zoom_function(
    function: &serde_json::Map<String, Value>,
    interpolates: bool,
) -> Result<Expression, ExpressionError> {
    if function.contains_key("property") {
        return Err(ExpressionError(
            "a function of a property is not supported".to_string(),
        ));
    }
    let malformed = || {
        ExpressionError(format!(
            "function {} is malformed",
            Value::from(function.clone())
        ))
    };

    let mut stops = function
        .get("stops")
        .and_then(Value::as_array)
        .ok_or_else(malformed)?
        .iter()
        .map(|stop| {
            let [zoom, value] = stop.as_array().ok_or_else(malformed)?.as_slice() else {
                return Err(malformed());
            };
            let value = match value {
                Value::Array(entries) => literal_array(entries)?,
                _ => literal_value(value)?,
            };
            Ok((
                zoom.as_f64().ok_or_else(malformed)?,
                Expression::Literal(value),
            ))
        })
        .collect::<Result<Vec<_>, ExpressionError>>()?;
    require_ascending(&stops)?;
    if stops.is_empty() {
        return Err(malformed());
    }

    let interpolates = match function.get("type").map(Value::as_str) {
        None => interpolates,
        Some(Some("exponential")) => true,
        Some(Some("interval")) => false,
        Some(_) => return Err(malformed()),
    };
    if interpolates {
        let base = match function.get("base") {
            None => 1.0,
            Some(base) => base.as_f64().ok_or_else(malformed)?,
        };
        return Ok(Expression::Interpolate {
            interpolation: Interpolation::Exponential(base),
            input: Box::new(Expression::Zoom),
            stops,
        });
    }
    let (_, first) = stops.remove(0);
    Ok(Expression::Step {
        input: Box::new(Expression::Zoom),
        default: Box::new(first),
        stops,
    })
}

pub(crate) fn literal_value(value: &Value) -> Result<ExprValue, ExpressionError> {
    match value {
        Value::Null => Ok(ExprValue::Null),
        Value::Bool(b) => Ok(ExprValue::Boolean(*b)),
        Value::Number(n) => n
            .as_f64()
            .map(ExprValue::Number)
            .ok_or_else(|| ExpressionError(format!("{n} is out of range"))),
        Value::String(s) => Ok(ExprValue::String(s.clone())),
        Value::Array(_) | Value::Object(_) => Err(ExpressionError(format!(
            "{value} is not a string, number or boolean"
        ))),
    }
}

pub(crate) fn literal_array(entries: &[Value]) -> Result<ExprValue, ExpressionError> {
    entries
        .iter()
        .map(literal_value)
        .collect::<Result<_, _>>()
        .map(ExprValue::Array)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_members_become_property_values() {
        let object: Value = serde_json::from_str(
            r#"{"name": "Springfield", "population": 30720, "area": 2.5,
                "capital": false, "nickname": null,
                "tags": ["a"], "nested": {"k": 1}}"#,
        )
        .unwrap();
        let read = |key: &str| PropertyValue::from_json(&object[key]);

        assert_eq!(
            read("name"),
            Some(PropertyValue::String("Springfield".into()))
        );
        assert_eq!(read("population"), Some(PropertyValue::Integer(30720)));
        assert_eq!(read("area"), Some(PropertyValue::Number(2.5)));
        assert_eq!(read("capital"), Some(PropertyValue::Boolean(false)));
        assert_eq!(read("nickname"), Some(PropertyValue::Null));
        assert_eq!(read("tags"), None);
        assert_eq!(read("nested"), None);
    }

    fn make_ctx(props: &[(&str, PropertyValue)], zoom: f64) -> EvalContext<'static> {
        let properties: HashMap<String, PropertyValue> = props
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        // Leak to get 'static lifetime for test convenience
        let props_box = Box::new(properties);
        let props_ref: &'static HashMap<String, PropertyValue> = Box::leak(props_box);
        EvalContext {
            properties: props_ref,
            zoom,
            geometry_type: "Point",
        }
    }

    #[test]
    fn eval_get() {
        let ctx = make_ctx(&[("name", PropertyValue::String("NYC".into()))], 10.0);
        let expr = Expression::Get("name".into());
        assert_eq!(evaluate(&expr, &ctx), ExprValue::String("NYC".into()));
    }

    #[test]
    fn eval_get_missing() {
        let ctx = make_ctx(&[], 10.0);
        let expr = Expression::Get("missing".into());
        assert_eq!(evaluate(&expr, &ctx), ExprValue::Null);
    }

    #[test]
    fn eval_math() {
        let ctx = make_ctx(&[("pop", PropertyValue::Number(1000.0))], 5.0);
        let expr = Expression::Mul(vec![
            Expression::Get("pop".into()),
            Expression::Literal(ExprValue::Number(0.001)),
        ]);
        assert_eq!(evaluate(&expr, &ctx), ExprValue::Number(1.0));
    }

    #[test]
    fn eval_comparison() {
        let ctx = make_ctx(&[("pop", PropertyValue::Number(5000.0))], 5.0);
        let expr = Expression::Gt(
            Box::new(Expression::Get("pop".into())),
            Box::new(Expression::Literal(ExprValue::Number(1000.0))),
        );
        assert_eq!(evaluate(&expr, &ctx), ExprValue::Boolean(true));
    }

    #[test]
    fn eval_match() {
        let ctx = make_ctx(
            &[("type", PropertyValue::String("residential".into()))],
            5.0,
        );
        let expr = Expression::Match {
            input: Box::new(Expression::Get("type".into())),
            cases: vec![
                (
                    ExprValue::String("residential".into()),
                    Expression::Literal(ExprValue::String("red".into())),
                ),
                (
                    ExprValue::String("commercial".into()),
                    Expression::Literal(ExprValue::String("blue".into())),
                ),
            ],
            fallback: Box::new(Expression::Literal(ExprValue::String("gray".into()))),
        };
        assert_eq!(evaluate(&expr, &ctx), ExprValue::String("red".into()));
    }

    #[test]
    fn eval_match_fallback() {
        let ctx = make_ctx(&[("type", PropertyValue::String("industrial".into()))], 5.0);
        let expr = Expression::Match {
            input: Box::new(Expression::Get("type".into())),
            cases: vec![(
                ExprValue::String("residential".into()),
                Expression::Literal(ExprValue::String("red".into())),
            )],
            fallback: Box::new(Expression::Literal(ExprValue::String("gray".into()))),
        };
        assert_eq!(evaluate(&expr, &ctx), ExprValue::String("gray".into()));
    }

    #[test]
    fn eval_interpolate_linear() {
        let ctx = make_ctx(&[], 7.5);
        let expr = Expression::Interpolate {
            interpolation: Interpolation::Linear,
            input: Box::new(Expression::Zoom),
            stops: vec![
                (5.0, Expression::Literal(ExprValue::Number(1.0))),
                (10.0, Expression::Literal(ExprValue::Number(5.0))),
            ],
        };
        let result = evaluate(&expr, &ctx).as_number().unwrap();
        assert!((result - 3.0).abs() < 0.01);
    }

    #[test]
    fn eval_step() {
        let ctx = make_ctx(&[], 7.0);
        let expr = Expression::Step {
            input: Box::new(Expression::Zoom),
            default: Box::new(Expression::Literal(ExprValue::Number(1.0))),
            stops: vec![
                (5.0, Expression::Literal(ExprValue::Number(2.0))),
                (10.0, Expression::Literal(ExprValue::Number(4.0))),
            ],
        };
        assert_eq!(evaluate(&expr, &ctx), ExprValue::Number(2.0));
    }

    #[test]
    fn eval_case() {
        let ctx = make_ctx(&[("pop", PropertyValue::Number(5000.0))], 5.0);
        let expr = Expression::Case(
            vec![
                (
                    Expression::Gt(
                        Box::new(Expression::Get("pop".into())),
                        Box::new(Expression::Literal(ExprValue::Number(10000.0))),
                    ),
                    Expression::Literal(ExprValue::String("big".into())),
                ),
                (
                    Expression::Gt(
                        Box::new(Expression::Get("pop".into())),
                        Box::new(Expression::Literal(ExprValue::Number(1000.0))),
                    ),
                    Expression::Literal(ExprValue::String("medium".into())),
                ),
            ],
            Box::new(Expression::Literal(ExprValue::String("small".into()))),
        );
        assert_eq!(evaluate(&expr, &ctx), ExprValue::String("medium".into()));
    }

    #[test]
    fn parse_get_expression() {
        let json: Value = serde_json::from_str(r#"["get", "name"]"#).unwrap();
        let expr = parse_expression(&json).unwrap();
        let ctx = make_ctx(&[("name", PropertyValue::String("test".into()))], 0.0);
        assert_eq!(evaluate(&expr, &ctx), ExprValue::String("test".into()));
    }

    #[test]
    fn parse_interpolate_expression_json() {
        let json: Value =
            serde_json::from_str(r#"["interpolate", ["linear"], ["zoom"], 5, 1, 10, 5]"#).unwrap();
        let expr = parse_expression(&json).unwrap();
        let ctx = make_ctx(&[], 7.5);
        let result = evaluate(&expr, &ctx).as_number().unwrap();
        assert!((result - 3.0).abs() < 0.01);
    }

    #[test]
    fn parse_match_expression_json() {
        let json: Value = serde_json::from_str(
            r##"["match", ["get", "type"], "residential", "#ff0000", "commercial", "#0000ff", "#808080"]"##,
        )
        .unwrap();
        let expr = parse_expression(&json).unwrap();
        let ctx = make_ctx(&[("type", PropertyValue::String("commercial".into()))], 0.0);
        assert_eq!(
            evaluate(&expr, &ctx).as_color(),
            Some(Color::rgb(0, 0, 255))
        );
    }

    #[test]
    fn parse_step_expression_json() {
        let json: Value =
            serde_json::from_str(r#"["step", ["get", "pop"], 1, 1000, 2, 5000, 4]"#).unwrap();
        let expr = parse_expression(&json).unwrap();
        let ctx = make_ctx(&[("pop", PropertyValue::Number(3000.0))], 0.0);
        assert_eq!(evaluate(&expr, &ctx), ExprValue::Number(2.0));
    }

    fn evaluate_json(expression: Value, ctx: &EvalContext) -> ExprValue {
        evaluate(&parse_expression(&expression).unwrap(), ctx)
    }

    #[test]
    fn a_string_that_is_a_color_name_stays_a_string() {
        let ctx = make_ctx(&[("class", PropertyValue::String("red".into()))], 0.0);
        assert_eq!(
            evaluate_json(json!(["==", ["get", "class"], "red"]), &ctx),
            ExprValue::Boolean(true)
        );
        assert_eq!(
            evaluate_json(json!(["concat", "white", " ", ["get", "class"]]), &ctx),
            ExprValue::String("white red".into())
        );
    }

    #[test]
    fn strings_become_colors_where_a_color_is_resolved() {
        let ctx = make_ctx(&[("color", PropertyValue::String("#ff0000".into()))], 5.0);
        let resolve = |expression: Value| {
            StyleValue::<Color>::Expression(parse_expression(&expression).unwrap()).resolve(&ctx)
        };
        assert_eq!(
            resolve(json!(["get", "color"])),
            Some(Color::rgb(255, 0, 0))
        );
        assert_eq!(
            resolve(json!([
                "interpolate",
                ["linear"],
                ["zoom"],
                0,
                "black",
                10,
                "#fff"
            ])),
            Some(Color::rgb(128, 128, 128))
        );
        assert_eq!(resolve(json!(["get", "missing"])), None);
    }

    #[test]
    fn exponential_interpolation_uses_the_distance_in_input_units() {
        let expression = json!(["interpolate", ["exponential", 2], ["zoom"], 5, 0, 15, 1]);
        // (2^5 - 1) / (2^10 - 1)
        let at_zoom_10 = evaluate_json(expression, &make_ctx(&[], 10.0))
            .as_number()
            .unwrap();
        assert!((at_zoom_10 - 31.0 / 1023.0).abs() < 1e-12, "{at_zoom_10}");

        let expression = json!(["interpolate", ["exponential", 0.5], ["zoom"], 5, 10, 8, 20]);
        // 10 + 10 * (0.5^1 - 1) / (0.5^3 - 1)
        let at_zoom_6 = evaluate_json(expression, &make_ctx(&[], 6.0))
            .as_number()
            .unwrap();
        assert!(
            (at_zoom_6 - (10.0 + 40.0 / 7.0)).abs() < 1e-12,
            "{at_zoom_6}"
        );
    }

    #[test]
    fn eval_color_interpolation() {
        let ctx = make_ctx(&[], 5.0);
        let expr = Expression::Interpolate {
            interpolation: Interpolation::Linear,
            input: Box::new(Expression::Zoom),
            stops: vec![
                (
                    0.0,
                    Expression::Literal(ExprValue::Color(Color::rgb(0, 0, 0))),
                ),
                (
                    10.0,
                    Expression::Literal(ExprValue::Color(Color::rgb(255, 255, 255))),
                ),
            ],
        };
        let result = evaluate(&expr, &ctx).as_color().unwrap();
        assert_eq!(result.r, 128);
        assert_eq!(result.g, 128);
        assert_eq!(result.b, 128);
    }
}
