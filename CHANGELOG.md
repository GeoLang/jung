# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

### Added

- 2026-12-28: `jung-classification-wasm` with `naturalBreaks` and
  `standardDeviationBreaks` for the browser, 30 kB.
- 2026-12-23: `fill-opacity`, `circle-opacity` and `background` layers.
  `jung-vello` applies `line-opacity`, which it ignored.
- 2026-12-23: stop functions, the operators `in`, `length`, `format` and
  `is-supported-script`, array labels in `match`, and every CSS color.
- 2026-12-23: the CLI takes `--zoom`, `--source` and `--source-layer`.

### Changed

- 2026-12-28: `ClassBreaks::standard_deviation` takes a whole number of
  deviations on each side of the mean.
- 2026-12-23: a style layer draws only the features that match its `source`,
  `source-layer`, `type`, `filter`, zoom range and `visibility`.
- 2026-12-23: `Renderer` and `SceneBuilder::build` take `SourceFeatures`, and
  `Layer::new` replaces `Layer::default`.
- 2026-12-23: an unsupported filter, expression, color or layer type is an
  error with the layer id. The `id` operator always gave null and is such an
  error.

### Fixed

- 2026-12-28: `natural_breaks` counts every repeat of a value. It counted
  equal values once, which moved the breaks.
- 2026-12-23: dash lengths are multiples of the line width, and a dash pattern
  of zeros no longer loops forever.
- 2026-12-17: style expressions keep text as text. `["==", ["get", "class"],
  "red"]` was never true and `concat` wrote `white` as
  `rgba(255,255,255,255)`. A color property now accepts a string a feature
  holds, so `["get", "color"]` draws where polygons disappeared.
- 2026-12-17: `["exponential", base]` uses the distance in input units, as
  Mapbox does. With base 2 from zoom 5 to 15, zoom 10 was 41% of the way in
  place of 3%.
- 2026-12-17: `jung-esri` puts a value equal to `classMaxValue` in that class,
  where it took the next class's symbol, and draws values outside every class
  with `defaultSymbol`. Class breaks come out as `case` in place of `step`.

### Removed

- 2026-12-30: the `clustering`, `heatmap` and `temporal` modules, and contours and hillshade
  in `topographic`, which nothing called.
- 2026-12-17: `jung_core::sld`, `jung_core::ogc::parse_wkt` and
  `jung_style::functions::evaluate_with_functions`. Nothing called them. The SLD
  reader ignored filters, `parse_wkt` gave no polygons for a `MULTIPOLYGON`, and
  the function registry was never used. Fenestra has an SLD reader.

### Added

- 2026-11-27: `jung-core` reads gdaldem colour files and colours values with
  them. `ColorFile::parse` takes the text `gdaldem color-relief` reads: a value,
  a percentage or `nv`, then red, green, blue and an optional alpha, or one of
  gdaldem's sixteen colour names and an optional alpha, split by spaces, tabs,
  commas or colons, with `#` and `/` comment lines. `ValueRamp::new` resolves
  the stops against a nodata value and, for percent stops, a `ValueRange`, and
  `ValueRamp::color` follows `GDALColorReliefGetRGBA`: linear interpolation by
  default, the end colours past the first and last stop, `ColorSelection::Exact`
  and `ColorSelection::Nearest` for gdaldem's `-exact_color_entry` and
  `-nearest_color_entry`. Nodata takes the `nv` colour, or transparent without
  one.

### Changed

- 2026-11-30: `jung-core` reads fonts with skrifa 0.50 instead of ttf-parser,
  which RUSTSEC-2026-0192 marks unmaintained. `FontFace::from_bytes` still
  rejects data without `head`, `hhea` and `maxp`, a units per em outside 16 to
  16384, and a font with no glyphs. It no longer checks the `maxp` version or
  the `head` index to location format. CFF glyphs now draw the edge from a contour's last point back to
  its start, which was missing and left those rows unfilled.
- 2026-11-26: `jung-mvt` encoder rounds tile coordinates to the nearest unit
  instead of truncating toward zero, and clips geometry at 2^30 - 1 tile units
  so every geometry delta fits the 2^31 - 1 the MVT spec allows. Repeated
  points in a line are written once, line parts left with one point are
  dropped, and a feature left with no geometry is not written. Input already in
  whole tile units, with no repeated line points, gives the same bytes as
  before.
- 2026-11-04: `jung-core` and `jung-vello` share their style and coordinate
  code, with no change to rendered output. New public items: `BBox::map_to_screen`
  and `Feature::eval_context` in `jung-core`, `resolve_color`, `resolve_f32` and
  `Default` for `Layer` in `jung-style`.
- 2026-11-04: CI and the release workflow call the reusable workflows in
  `GeoLang/.github`. The `jung-<target>.tar.gz` archives are unchanged.
- 2026-09-16: docs match the code. The README's build section says 340 tests,
  which is what `cargo test --all` lists, not 338. The docs page quick start
  builds the `features` vector it passes to `render`, so the snippet compiles.

### Added

- 2026-11-26: `jung-mvt` encodes tiles as well as decoding them. `encode_tile`
  takes `MvtLayer`s of `MvtFeature`s in projected coordinates plus the tile's
  bbox, and `MVT_MEDIA_TYPE` and `DEFAULT_EXTENT` are public. The encoder came
  from `fenestra-core::mvt`, with one change: integer properties are written as
  `sint_value`. Fenestra wrote zigzag-encoded integers into `int_value`, so MVT
  readers saw 4 as 8 and -1 as 1. `thiserror` is still the only dependency.
- 2026-11-26: `jung-mvt` encoder: `MvtGeometry::Polygon` holds `MvtPolygon`s,
  each an exterior and its holes, in place of a flat ring list. Rings in either
  winding are rewound after quantizing so exteriors have positive area and
  holes negative in tile coordinates, as the spec requires. Rings left with
  under three points or no area are dropped, and a dropped exterior drops its
  holes. `MvtFeature::properties` is a `BTreeMap`, so a tile's bytes depend
  only on its input.
- `jung-core`: `geojson::parse_geojson_geometry` reads every GeoJSON geometry
  type. `jung-cli` and `jung-wasm` both call it, so lines and polygons render
  instead of being dropped, a GeometryCollection becomes one feature per member
  sharing the feature's properties, and a geometry that does not parse fails the
  whole input naming the feature index. `jung-cli` computes its default bbox
  from every geometry, not only points.
- `jung-wasm`: `render_to_pixels` is now a method on an exported `Renderer`
  class, and `add_font(family, bytes)` feeds caller-supplied TTF/OTF into the
  label pass, so browser renders carry labels. Unreadable font bytes throw.
- `jung-style`: `PropertyValue::from_json` and `properties_from_json` read a
  GeoJSON `properties` object. `jung-cli` and `jung-wasm` both use them, so
  `{name}` tokens and data-driven expressions resolve against real feature
  properties instead of an empty map. Arrays and objects are dropped.

- `jung-core`: labels render on the default path. `Renderer::render` reads
  `text-field`, `text-size`, `text-font` and `text-color`, expands `{property}`
  tokens, deconflicts by priority derived from text size, places point labels
  straight and line labels along the geometry, and rasterizes through the TTF
  path. Fonts come from the caller via `Renderer::with_fonts`, and
  `text_layers_without_font` names the layers skipped when none is given.
  `Renderer::place_labels` returns the placements without drawing them.
  Polygons do not label.
- `jung-cli`: `--font` and `--font-family`, and a warning naming the text layers
  skipped for want of a font.

- `jung-vello`: text layers draw. `SceneBuilder::with_font` takes TTF/OTF bytes
  and `build` encodes a `text-field` as a vello glyph run at `text-size` in
  `text-color`, centred on a point or on the centroid of a polygon's exterior
  ring. Glyph ids and advances come from skrifa, the font crate vello already
  reads outlines with. One face draws every text layer whatever `text-font`
  names: there is no discovery, no fallback, no kerning, no halo, no collision
  deconfliction, and lines do not label.
- `jung-core`: `renderer::expand_property_tokens`, `renderer::DEFAULT_TEXT_SIZE_PX`,
  `renderer::DEFAULT_TEXT_COLOR` and `ogc::polygon_centroid` are public, so
  `jung-vello` reads `{property}` tokens and the Mapbox defaults the same way
  the CPU renderer does.

### Fixed

- 2026-12-17: `ogc::polygon_centroid`, where `jung-vello` centres polygon
  labels, was metres to hundreds of metres off for a 10 m building in lon/lat or
  Web Mercator, so its label was drawn beside it.

### Removed

- `jung-core`: the bitmap font path. `label.rs` (the old `LabelEngine`, no
  priority, 5x7 glyphs) is deleted whole, and `curved_label.rs` loses its
  bitmap renderer half plus the `color`/`halo_color`/`halo_width` params only
  it read. `PriorityLabelEngine` and the TTF pass are the label path.
- `jung-core`: `output` and `print_layout`. SVG export, print buffers and page
  furniture are gone. Fenestra prints PDFs with printpdf and tiny-skia, and
  ViewTopia prints client-side, so nothing consumed them. Test count 322 → 316.

### Changed

- README no longer claims ViewTopia styles maps through jung-wasm. It names the
  real callers (`jung-esri` in ptolemy, `jung-mvt` in terravista) and that
  `Renderer` draws points, lines and polygons. Test count 323 → 322.

## [0.2.0] - 2026-08-13

### Added

- `jung-mvt`: standalone Mapbox Vector Tile v2 decoder, geometry in tile units, `thiserror` its only dependency.
- `jung-esri`: translates Esri `drawingInfo` into Mapbox GL style layers plus a list of what could not be translated.
- `jung-esri`: `esriPMS` and `esriPFS` symbols with inline `imageData` become `icon-image` and `fill-pattern` layers plus a map of named data uri images to register.

### Fixed

- `jung-core`: multipolygon vector tile features decoded as one polygon whose extra parts were holes. Rings are now classified by winding as the spec requires, so a tile feature with several exterior rings decodes to `Geometry::MultiPolygon`. `jung-core::mvt` is now an adapter over `jung-mvt` that keeps its 0 to 1 normalisation and y flip.

## [0.1.0] - 2026-05-30

### Added

- Initial release.
