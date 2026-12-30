// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "GridMat",
    platforms: [
        .iOS(.v17)
    ],
    products: [
        .library(
            name: "GridMatApp",
            targets: ["GridMatApp"]
        )
    ],
    targets: [
        // On macOS, run `.agents/skills/mobile-wallpaper-specialist/scripts/build_xcframework.sh`
        // to produce `GridMatFFI.xcframework` and switch this target to link the XCFramework:
        //   .binaryTarget(name: "cuttingmat_ffiFFI", path: "GridMatFFI.xcframework")
        .systemLibrary(
            name: "cuttingmat_ffiFFI",
            path: "GridMat/Generated"
        ),
        .target(
            name: "GridMatApp",
            dependencies: ["cuttingmat_ffiFFI"],
            path: "GridMat",
            exclude: [
                "Info.plist",
                "GridMat.entitlements",
                "Generated/cuttingmat_ffiFFI.h",
                "Generated/cuttingmat_ffiFFI.modulemap"
            ]
        )
    ]
)
