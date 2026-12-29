//! 把 NSIS 安裝檔包進執行檔。由 scripts/build.js 用環境變數 SETUP_PAYLOAD 指定；
//! 沒有指定時（例如跑測試）包一個空檔。

use std::{env, fs, path::Path};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("payload.exe");
    println!("cargo:rerun-if-env-changed=SETUP_PAYLOAD");
    match env::var("SETUP_PAYLOAD") {
        Ok(file) => {
            println!("cargo:rerun-if-changed={file}");
            fs::copy(file, out).expect("讀不到要包進去的安裝檔");
        }
        Err(_) => fs::write(out, []).unwrap(),
    }

    let manifest = root.join("Cargo.toml");
    println!("cargo:rerun-if-changed={}", manifest.display());
    let manifest = fs::read_to_string(manifest).unwrap();
    let version = manifest
        .lines()
        .find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"'))
        .unwrap();
    println!("cargo:rustc-env=APP_VERSION={version}");

    // 解開後的大小，用來推算進度
    let exe = root.join("target/release/lyrisle.exe");
    let fonts = fs::read_dir(root.join("fonts")).unwrap().flatten();
    let size: u64 = fonts
        .filter_map(|f| f.metadata().ok())
        .map(|m| m.len())
        .sum();
    let size = size + fs::metadata(exe).map_or(0, |m| m.len());
    println!("cargo:rustc-env=UNPACKED={size}");

    let numbers: Vec<u64> = version.split('.').map(|n| n.parse().unwrap()).collect();
    let packed = numbers[0] << 48 | numbers[1] << 32 | numbers[2] << 16;
    let mut resource = tauri_winres::WindowsResource::new();
    resource
        .set_icon(root.join("icons/icon.ico").to_str().unwrap())
        .set("ProductName", "Lyrisle")
        .set("FileDescription", "Lyrisle Setup")
        .set("ProductVersion", version)
        .set("FileVersion", version)
        .set_version_info(tauri_winres::VersionInfo::PRODUCTVERSION, packed)
        .set_version_info(tauri_winres::VersionInfo::FILEVERSION, packed)
        // 只裝給目前的使用者，不需要系統管理員權限
        .set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
<requestedExecutionLevel level="asInvoker" uiAccess="false"/>
</requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
<supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
</application></compatibility></assembly>"#,
        );
    resource.compile().expect("無法加入圖示與版本資訊");
}
