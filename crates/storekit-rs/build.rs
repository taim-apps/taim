use std::env;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=swift-bridge");
    println!("cargo:rerun-if-env-changed=DOCS_RS");
    println!("cargo:rerun-if-env-changed=SDKROOT");
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");

    if env::var("DOCS_RS").is_ok() {
        return;
    }

    println!("cargo:rustc-link-lib=framework=StoreKit");
    println!("cargo:rustc-link-lib=framework=Foundation");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let ios = target_os == "ios";
    // Swift 桥的 triple 必须跟随目标操作系统：Xcode 在 iOS 构建中导出 SDKROOT=iphoneos，
    // 若仍按 macOS triple 编译，清单会用 iOS SDK 编出 macOS 静态库并链接错误的 Swift 运行时。
    let swift_triple: &str = match (target_os.as_str(), env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default().as_str()) {
        ("macos", "x86_64") => "x86_64-apple-macosx",
        ("macos", "aarch64") => "arm64-apple-macosx",
        ("ios", "aarch64") if env::var("SDKROOT").unwrap_or_default().contains("Simulator") => {
            "arm64-apple-ios-simulator"
        }
        ("ios", "aarch64") => "arm64-apple-ios",
        (os, arch) => panic!("storekit: unsupported target '{arch}-{os}'"),
    };
    let ios_simulator = swift_triple.ends_with("-simulator");

    let swift_dir = "swift-bridge";
    let out_dir = env::var("OUT_DIR").expect("OUT_DIR should be set by cargo");
    let swift_build_dir = format!("{out_dir}/swift-build");

    let swift_args = vec![
        "build",
        "-c",
        "release",
        "--triple",
        swift_triple,
        "--package-path",
        swift_dir,
        "--scratch-path",
        &swift_build_dir,
    ];

    let mut swift_build = Command::new("swift");
    swift_build.args(&swift_args).args(["--jobs", "4"]);
    if ios {
        // SwiftPM 按宿主平台编译清单，继承 iOS SDKROOT 会导致清单编译失败；
        // 只让实际 Swift 目标用 iOS SDK，清掉清单编译环境的 SDKROOT。
        let sdkroot = env::var("SDKROOT").unwrap_or_default();
        if !sdkroot.is_empty() {
            swift_build.env_remove("SDKROOT");
            swift_build.args(["--sdk", &sdkroot]);
        }
        // Swift 桥的 `@available(macOS ...)` 注解沿用 macOS 版本门槛，
        // 在 iOS 低部署目标上按同一组 API 门槛编译；运行期由系统版本检查兜底。
        swift_build.args(["-Xswiftc", "-Xfrontend", "-Xswiftc", "-disable-availability-checking"]);
    }
    let output = swift_build.output().expect("Failed to build Swift bridge");

    assert!(
        output.status.success(),
        "Swift build failed ({}):\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let output = swift_build
        .arg("--show-bin-path")
        .output()
        .expect("failed to query the Swift product path");
    assert!(
        output.status.success(),
        "Swift product path query failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let swift_bin_dir = String::from_utf8(output.stdout).expect("Swift product path must be UTF-8");
    let swift_bin_dir = swift_bin_dir.trim();
    assert!(!swift_bin_dir.is_empty(), "Swift product path is empty");

    println!("cargo:rustc-link-search=native={swift_bin_dir}");
    println!("cargo:rustc-link-lib=static=StoreKitBridge");
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");

    if let Ok(output) = Command::new("xcode-select").arg("-p").output() {
        if output.status.success() {
            let xcode_path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let swift_lib = if ios_simulator {
                "iphonesimulator"
            } else if ios {
                "iphoneos"
            } else {
                "macosx"
            };
            let swift_lib_path =
                format!("{xcode_path}/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/{swift_lib}");
            println!("cargo:rustc-link-search=native={swift_lib_path}");
        }
    }

    // Rust 的 aarch64-apple-ios 目标默认最低版本为 10.0，会让 ld 隐藏较新的 libSystem 符号；
    // 这里按目标收敛到 iOS 15，与 Xcode target 的 IPHONEOS_DEPLOYMENT_TARGET 保持一致。
    if ios_simulator {
        println!("cargo:rustc-link-arg=-platform_version");
        println!("cargo:rustc-link-arg=ios-simulator");
        println!("cargo:rustc-link-arg=15.0");
    } else if ios {
        println!("cargo:rustc-link-arg=-platform_version");
        println!("cargo:rustc-link-arg=ios");
        println!("cargo:rustc-link-arg=15.0");
    } else {
        println!("cargo:rustc-link-arg=-mmacosx-version-min=12.0");
    }
}
