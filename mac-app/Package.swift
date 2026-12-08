// swift-tools-version: 6.2
// 사카두 맥 앱: Swift(AppKit) 화면 + Rust 공용 코드(정적 라이브러리 libsakadu_bridge.a).
// 빌드·실행은 scripts/build.sh가 한다 (Rust 라이브러리 → swift build → Sakadu.app 묶기).
import Foundation
import PackageDescription

// Rust 라이브러리 자리: 저장소의 target/<프로필>. 스크립트가 SAKADU_RUST_PROFILE로 debug/release를 고른다
let here = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let profile = ProcessInfo.processInfo.environment["SAKADU_RUST_PROFILE"] ?? "release"
let rustLib = here.deletingLastPathComponent().appendingPathComponent("target/\(profile)").path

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
            ]
        ),
    ]
)
