# Jung

[![CI](https://github.com/GeoLang/jung/actions/workflows/ci.yml/badge.svg)](https://github.com/GeoLang/jung/actions)
[![License: AGPL-3.0](https://img.shields.io/badge/License-AGPL--3.0-blue.svg)](LICENSE)

Jung is a Rust symbology and rendering engine. It uses Mapbox GL styles to
render geospatial features to RGBA pixels or build a Vello scene for a caller
to draw on the GPU. It also encodes and decodes Mapbox Vector Tiles.

## Quick Start

From a checkout, install the CLI and render a green rectangle:

```sh
cargo install --path crates/jung-cli
cat > data.geojson <<'EOF'
{"type":"FeatureCollection","features":[{"type":"Feature","properties":{},"geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,1],[0,0]]]}}]}
EOF
cat > style.json <<'EOF'
{"version":8,"layers":[{"id":"park","type":"fill","source":"data","paint":{"fill-color":"#228b22"}}]}
EOF
jung --style style.json --input data.geojson --output tile.rgba --width 256 --height 256
```

The output is 262,144 bytes of raw RGBA. To view it as a PNG with ImageMagick
installed, run `magick -size 256x256 -depth 8 rgba:tile.rgba tile.png`.

## Documentation

- [Features and renderer limits](docs/reference.md#features)
- [Rust examples](docs/reference.md#library-usage) and [WebAssembly](docs/reference.md#webassembly)
- [Styles and expressions](docs/reference.md#style-specification)
- [GitHub Pages and API reference](https://geolang.github.io/jung/)

## License

AGPL-3.0-or-later, see [LICENSE](LICENSE).

Copyright (C) 2026 Grok Image Compression Inc.
