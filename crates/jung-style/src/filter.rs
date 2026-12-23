use crate::expr::{
    ExprValue, Expression, ExpressionError, literal_array, literal_value, parse_expression,
};
use serde_json::Value;

pub fn parse_filter(filter: &Value) -> Result<Expression, ExpressionError> {
    if is_expression_filter(filter) {
        parse_expression(filter)
    } else {
        parse_legacy_filter(filter)
    }
}

fn is_expression_filter(filter: &Value) -> bool {
    let Some([operator, arguments @ ..]) = filter.as_array().map(Vec::as_slice) else {
        return false;
    };
    match operator.as_str() {
        Some("all" | "any") => arguments.iter().any(is_expression_filter),
        Some("==" | "!=" | "<" | "<=" | ">" | ">=") => {
            arguments.len() != 2 || arguments.iter().any(Value::is_array)
        }
        Some("in") => {
            arguments.len() >= 2 && (!arguments[0].is_string() || arguments[1].is_array())
        }
        Some("has" | "!has" | "!in" | "none") => false,
        _ => true,
    }
}

fn parse_legacy_filter(filter: &Value) -> Result<Expression, ExpressionError> {
    let malformed = || ExpressionError(format!("filter {filter} is malformed"));
    let (operator, arguments) = match filter {
        Value::Bool(matches) => return Ok(Expression::Literal(ExprValue::Boolean(*matches))),
        Value::Array(entries) => match entries.as_slice() {
            [Value::String(operator), arguments @ ..] => (operator.as_str(), arguments),
            _ => return Err(malformed()),
        },
        _ => return Err(malformed()),
    };

    if let "all" | "any" | "none" = operator {
        let children = arguments
            .iter()
            .map(parse_legacy_filter)
            .collect::<Result<_, _>>()?;
        return Ok(match operator {
            "all" => Expression::All(children),
            "any" => Expression::Any(children),
            _ => Expression::Not(Box::new(Expression::Any(children))),
        });
    }

    let [Value::String(key), values @ ..] = arguments else {
        return Err(malformed());
    };
    let property = match key.as_str() {
        "$id" => {
            return Err(ExpressionError(
                "a filter on \"$id\" is not supported".to_string(),
            ));
        }
        "$type" if !matches!(operator, "==" | "!=" | "in" | "!in") => return Err(malformed()),
        "$type" => Expression::GeometryType,
        _ => Expression::Get(key.clone()),
    };

    let matches = match (operator, values) {
        ("has" | "!has", []) => Expression::Has(key.clone()),
        ("in" | "!in", _) => Expression::In(
            Box::new(property),
            Box::new(Expression::Literal(literal_array(values)?)),
        ),
        ("==" | "!=" | "<" | "<=" | ">" | ">=", [value]) => {
            let compare = match operator {
                "==" => Expression::Eq,
                "!=" => Expression::Neq,
                "<" => Expression::Lt,
                "<=" => Expression::Lte,
                ">" => Expression::Gt,
                _ => Expression::Gte,
            };
            compare(
                Box::new(property),
                Box::new(Expression::Literal(literal_value(value)?)),
            )
        }
        _ => return Err(malformed()),
    };
    Ok(match operator {
        "!has" | "!in" => Expression::Not(Box::new(matches)),
        _ => matches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::{EvalContext, PropertyValue, evaluate};
    use serde_json::json;
    use std::collections::HashMap;

    fn matches(filter: Value) -> bool {
        let properties = HashMap::from([
            ("kind".to_string(), PropertyValue::String("highway".into())),
            ("lanes".to_string(), PropertyValue::Integer(4)),
        ]);
        let ctx = EvalContext {
            properties: &properties,
            zoom: 10.0,
            geometry_type: "LineString",
        };
        match evaluate(&parse_filter(&filter).unwrap(), &ctx) {
            ExprValue::Boolean(matches) => matches,
            other => panic!("{filter} evaluates to {other:?}"),
        }
    }

    #[test]
    fn legacy_filters_test_the_property_they_name() {
        for (filter, expected) in [
            (json!(["==", "kind", "highway"]), true),
            (json!(["==", "kind", "rail"]), false),
            (json!(["!=", "kind", "rail"]), true),
            (json!(["!=", "missing", "rail"]), true),
            (json!([">", "lanes", 3]), true),
            (json!([">=", "lanes", 5]), false),
            (json!(["<", "lanes", "5"]), false),
            (json!(["<=", "missing", 5]), false),
            (json!(["in", "kind", "rail", "highway"]), true),
            (json!(["in", "kind", "high"]), false),
            (json!(["in", "kind"]), false),
            (json!(["!in", "kind", "rail", "path"]), true),
            (json!(["has", "lanes"]), true),
            (json!(["!has", "lanes"]), false),
            (json!(["==", "$type", "LineString"]), true),
            (json!(["in", "$type", "Point", "Polygon"]), false),
            (
                json!(["all", ["has", "kind"], ["==", "kind", "rail"]]),
                false,
            ),
            (json!(["any", ["has", "missing"], ["==", "lanes", 4]]), true),
            (
                json!(["none", ["has", "missing"], ["==", "lanes", 4]]),
                false,
            ),
            (json!(["any"]), false),
            (json!(["all"]), true),
            (json!(true), true),
        ] {
            assert_eq!(matches(filter.clone()), expected, "{filter}");
        }
    }

    #[test]
    fn expression_filters_are_evaluated_as_expressions() {
        for (filter, expected) in [
            (json!(["==", ["get", "kind"], "highway"]), true),
            (
                json!(["in", ["get", "kind"], ["literal", ["rail", "path"]]]),
                false,
            ),
            (json!(["in", "way", ["get", "kind"]]), true),
            (
                json!(["match", ["get", "kind"], ["rail", "highway"], true, false]),
                true,
            ),
            (
                json!([
                    "all",
                    ["has", "kind"],
                    ["!", ["has", "missing"]],
                    ["==", ["geometry-type"], "LineString"]
                ]),
                true,
            ),
            (json!(["<=", ["length", ["get", "kind"]], 5]), false),
            (json!([">=", ["zoom"], ["+", ["get", "lanes"], 7]]), false),
        ] {
            assert_eq!(matches(filter.clone()), expected, "{filter}");
        }
    }
}
