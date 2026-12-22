// swift-tools-version: 6.2
// 사카두 맥 앱: Swift(AppKit) 화면 + Rust 공용 코드(정적 라이브러리 libsakadu_bridge.a).
// 빌드·실행은 scripts/build.sh가 한다 (Rust 라이브러리 → swift build → Sakadu.app 묶기).
import Foundation
import PackageDescription

// Rust 라이브러리 자리: 저장소의 target/<프로필>. 스크립트가 SAKADU_RUST_PROFILE로 debug/release를 고른다.
// 칩을 정해 빌드할 때는(build.sh --universal) SAKADU_RUST_TARGET을 넘긴다: target/<대상>/<프로필>
let here = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let profile = ProcessInfo.processInfo.environment["SAKADU_RUST_PROFILE"] ?? "release"
let rustTarget = ProcessInfo.processInfo.environment["SAKADU_RUST_TARGET"] ?? ""
let rustLib = here.deletingLastPathComponent().appendingPathComponent(rustTarget.isEmpty ? "target/\(profile)" : "target/\(rustTarget)/\(profile)").path

// 실행 파일에 실제 SDK 판 번호를 찍는다. swift build의 새 빌드 엔진은 링크할 때 clang에 --sysroot만 넘겨,
// clang이 SDK 판을 못 읽고 최소 판(14.0)을 SDK 판으로 찍는다. 그러면 맥이 옛 SDK 앱으로 보고 새 모습(떠 있는 유리 사이드바 등)을 끈다.
// 스크립트가 SAKADU_SDK_PATH로 SDK 자리를 넘긴다
let sdkLink: [LinkerSetting] = ProcessInfo.processInfo.environment["SAKADU_SDK_PATH"].map {
    [.unsafeFlags(["-Xclang-linker", "-isysroot", "-Xclang-linker", $0])]
} ?? []

let package = Package(
    name: "Sakadu",
    platforms: [.macOS(.v14)],
    targets: [
        .target(
            name: "SakaduBridge",
            path: "Sources/SakaduBridge",
            linkerSettings: [
                .unsafeFlags(["-L", rustLib]),
                .linkedLibrary("sakadu_bridge"),
                .linkedFramework("CoreFoundation"),
            ]
        ),
        .executableTarget(
            name: "Sakadu",
            dependencies: ["SakaduBridge"],
            path: "Sources/Sakadu",
            swiftSettings: [.defaultIsolation(MainActor.self)],
            linkerSettings: [
                .linkedFramework("AppKit"),
                .linkedFramework("Quartz"),
                .linkedFramework("UniformTypeIdentifiers"),
                .linkedFramework("AVKit"),
                .linkedFramework("AVFoundation"),
            ] + sdkLink
        ),
    ]
)
