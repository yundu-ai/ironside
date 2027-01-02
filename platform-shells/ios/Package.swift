// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "IronsideShell",
    platforms: [.iOS(.v16)],
    products: [
        .library(name: "IronsideShell", targets: ["IronsideShell"])
    ],
    targets: [
        .target(
            name: "CIronsideBridge",
            path: "CIronsideBridge",
            publicHeadersPath: "include",
            cSettings: [
                .define("IRONSIDE_PREVIEW_CLIENT", .when(configuration: .debug)),
            ]
        ),
        .target(
            name: "IronsideShell",
            dependencies: ["CIronsideBridge"],
            path: ".",
            exclude: ["README.md", "IronsideBridge.h", "Package.swift", "App", "CIronsideBridge", "project.yml", "build", "IronsideDemoApp.xcodeproj"],
            sources: [
                "Generated/IronsideControlPlane.swift",
                "IronsideMetalView.swift",
                "IronsideKeyboardInsetAnimator.swift",
                "IronsideSystemCapabilities.swift",
                "IronsideOsCapabilities.swift",
                "IronsideOsCapabilitiesSecurity.swift",
                "IronsideOsCapabilitiesSharing.swift",
                "IronsideOsCapabilitiesDevice.swift",
                "IronsideTextInputBridge.swift",
                "IronsidePlatformViewDtos.swift",
                "IronsidePlatformViewHost.swift",
                "PlatformView/Delegates.swift",
                "IronsideNativeIslandHost.swift",
                "IronsideAccessibility.swift",
                "IronsidePreviewHost.swift",
                "IronsideDeviceSelfTest.swift",
                "IronsideViewController.swift",
            ],
            swiftSettings: [
                .define("IRONSIDE_PREVIEW_CLIENT", .when(configuration: .debug)),
            ]
        )
    ]
)
