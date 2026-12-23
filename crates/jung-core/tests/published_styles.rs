use jung_core::geometry::{Feature, Geometry, Point, SourceFeatures};
use jung_core::renderer::{BBox, PixelBuffer, Renderer};
use jung_style::{PropertyValue, Style, parse_style};

const PROTOMAPS_LIGHT: &str = include_str!("fixtures/protomaps-light-style.json");
const OPENFREEMAP_DARK: &str = include_str!("fixtures/openfreemap-dark-style.json");

const SIZE: u32 = 100;
const BBOX: BBox = BBox {
    min_x: 0.0,
    min_y: 0.0,
    max_x: 100.0,
    max_y: 100.0,
};

struct VectorLayer {
    source_layer: &'static str,
    features: Vec<Feature>,
}

fn feature(geometry: Geometry, properties: &[(&str, &str)]) -> Feature {
    Feature {
        geometry,
        properties: properties
            .iter()
            .map(|(name, value)| (name.to_string(), PropertyValue::String(value.to_string())))
            .collect(),
    }
}

fn rectangle(left: f64, right: f64) -> Geometry {
    Geometry::Polygon {
        exterior: [
            (left, 0.0),
            (right, 0.0),
            (right, 100.0),
            (left, 100.0),
            (left, 0.0),
        ]
        .map(|(x, y)| Point { x, y })
        .to_vec(),
        holes: Vec::new(),
    }
}

fn vertical_line(x: f64) -> Geometry {
    Geometry::LineString(vec![Point { x, y: 0.0 }, Point { x, y: 100.0 }])
}

fn render(json: &str, source: &str, layers: &[VectorLayer], zoom: f64) -> PixelBuffer {
    let style: Style = parse_style(json).unwrap();
    assert_eq!(style.only_source().unwrap(), Some(source));
    let sources: Vec<SourceFeatures> = layers
        .iter()
        .map(|layer| SourceFeatures {
            source,
            source_layer: Some(layer.source_layer),
            features: &layer.features,
        })
        .collect();
    Renderer::new(SIZE, SIZE)
        .unwrap()
        .render_at_zoom(&style, &sources, &BBOX, zoom)
        .unwrap()
}

fn color_at_column(buffer: &PixelBuffer, x: u32) -> [u8; 4] {
    let index = ((SIZE / 2 * buffer.width + x) * 4) as usize;
    buffer.data[index..index + 4].try_into().unwrap()
}

#[test]
fn protomaps_light_paints_each_feature_with_its_layer() {
    let layers = [
        VectorLayer {
            source_layer: "earth",
            features: vec![feature(rectangle(10.0, 100.0), &[])],
        },
        VectorLayer {
            source_layer: "landuse",
            features: vec![
                feature(rectangle(20.0, 30.0), &[("kind", "park")]),
                feature(rectangle(30.0, 40.0), &[("kind", "hospital")]),
                feature(rectangle(40.0, 50.0), &[("kind", "unknown to the style")]),
            ],
        },
        VectorLayer {
            source_layer: "water",
            features: vec![feature(rectangle(50.0, 60.0), &[("kind", "lake")])],
        },
        VectorLayer {
            source_layer: "buildings",
            features: vec![feature(rectangle(60.0, 70.0), &[("kind", "building")])],
        },
        VectorLayer {
            source_layer: "roads",
            features: vec![feature(vertical_line(85.0), &[("kind", "highway")])],
        },
        VectorLayer {
            source_layer: "not in the style",
            features: vec![feature(rectangle(0.0, 100.0), &[("kind", "park")])],
        },
    ];
    let close = render(PROTOMAPS_LIGHT, "protomaps", &layers, 15.0);

    assert_eq!(color_at_column(&close, 5), [0xcc, 0xcc, 0xcc, 255]);
    assert_eq!(color_at_column(&close, 15), [0xe2, 0xdf, 0xda, 255]);
    assert_eq!(color_at_column(&close, 25), [0x9c, 0xd3, 0xb4, 255]);
    assert_eq!(color_at_column(&close, 35), [0xe4, 0xda, 0xd9, 255]);
    assert_eq!(color_at_column(&close, 45), [0xe2, 0xdf, 0xda, 255]);
    assert_eq!(color_at_column(&close, 55), [0x80, 0xde, 0xea, 255]);
    // the style gives buildings #cccccc at half opacity, over #e2dfda earth
    for (channel, expected) in color_at_column(&close, 65)
        .into_iter()
        .zip([0xd7, 0xd5, 0xd3, 255])
    {
        assert!(channel.abs_diff(expected) <= 1, "{channel} vs {expected}");
    }
    assert_eq!(color_at_column(&close, 85), [255, 255, 255, 255]);

    let white_columns = |buffer: &PixelBuffer| {
        (71..100)
            .filter(|x| color_at_column(buffer, *x) == [255, 255, 255, 255])
            .count()
    };
    let far = render(PROTOMAPS_LIGHT, "protomaps", &layers, 6.0);
    // 5 pixels wide at zoom 15, 1.1 at zoom 6
    assert!(white_columns(&far) > 0);
    assert!(white_columns(&close) >= white_columns(&far) + 3);
    // a park has opacity 0 at zoom 6
    assert_eq!(color_at_column(&far, 25), [0xe2, 0xdf, 0xda, 255]);
}

#[test]
fn openfreemap_dark_paints_each_feature_with_its_layer() {
    let layers = [
        VectorLayer {
            source_layer: "water",
            features: vec![
                feature(rectangle(10.0, 20.0), &[("class", "lake")]),
                feature(rectangle(20.0, 30.0), &[("brunnel", "tunnel")]),
            ],
        },
        VectorLayer {
            source_layer: "transportation",
            features: vec![
                feature(vertical_line(50.0), &[("class", "motorway")]),
                feature(vertical_line(80.0), &[("class", "ferry")]),
            ],
        },
        VectorLayer {
            source_layer: "landuse",
            features: vec![feature(rectangle(60.0, 70.0), &[("class", "residential")])],
        },
    ];
    let background = [12, 12, 12, 255];

    let close = render(OPENFREEMAP_DARK, "openmaptiles", &layers, 14.0);
    assert_eq!(color_at_column(&close, 5), background);
    assert_eq!(color_at_column(&close, 15), [27, 27, 29, 255]);
    assert_eq!(color_at_column(&close, 25), background);
    assert_eq!(color_at_column(&close, 50), [0, 0, 0, 255]);
    assert_eq!(color_at_column(&close, 80), background);
    // the residential layer stops at zoom 9
    assert_eq!(color_at_column(&close, 65), background);

    // hsl(0,2%,5%) at opacity 0.4 over the background
    let far = render(OPENFREEMAP_DARK, "openmaptiles", &layers, 8.0);
    for channel in &color_at_column(&far, 65)[..3] {
        assert!((12..=13).contains(channel), "{channel}");
    }
}
