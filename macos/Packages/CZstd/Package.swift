// swift-tools-version: 5.9
// Zstandard 1.5.7, decoder only: Codex compresses its older logs and macOS has no decoder.
// `zstddeclib.c` is made from https://github.com/facebook/zstd/releases/tag/v1.5.7 by
//     cd build/single_file_libs
//     python3 combine.py -r ../../lib -x legacy/zstd_legacy.h -o zstddeclib.c zstddeclib-in.c
// and the headers are copied from `lib/`.
import PackageDescription

let package = Package(
    name: "CZstd",
    products: [.library(name: "CZstd", targets: ["CZstd"])],
    targets: [.target(name: "CZstd")]
)
