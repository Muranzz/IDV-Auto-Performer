use std::path::{Path, PathBuf};
use std::process::Command;

fn version_tuple(version: &str) -> [u16; 4] {
    let mut out = [0u16; 4];
    for (i, part) in version.split('.').take(4).enumerate() {
        out[i] = part.parse().unwrap_or(0);
    }
    out
}

fn find_rc() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("RC") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(sdk) = std::env::var("WindowsSdkDir") {
        let bin = Path::new(&sdk).join("bin");
        if let Ok(entries) = std::fs::read_dir(&bin) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("x64").join("rc.exe"))
                .filter(|p| p.is_file())
                .collect();
            candidates.sort();
            if let Some(p) = candidates.pop() {
                return Some(p);
            }
        }
    }
    for root in [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ] {
        if let Ok(entries) = std::fs::read_dir(root) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("x64").join("rc.exe"))
                .filter(|p| p.is_file())
                .collect();
            candidates.sort();
            if let Some(p) = candidates.pop() {
                return Some(p);
            }
        }
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|p| p.join("rc.exe"))
            .find(|p| p.is_file())
    })
}

fn find_sdk_includes() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(sdk) = std::env::var("WindowsSdkDir") {
        roots.push(Path::new(&sdk).join("Include"));
    }
    roots.push(PathBuf::from(
        r"C:\Program Files (x86)\Windows Kits\10\Include",
    ));
    roots.push(PathBuf::from(r"C:\Program Files\Windows Kits\10\Include"));
    for root in roots {
        if let Ok(entries) = std::fs::read_dir(&root) {
            let mut versions: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            versions.sort();
            if let Some(ver) = versions.pop() {
                let um = ver.join("um");
                let shared = ver.join("shared");
                return [um, shared].into_iter().filter(|p| p.is_dir()).collect();
            }
        }
    }
    Vec::new()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".to_string());
    let v = version_tuple(&version);
    let name = "第五人格演奏助手";

    // Embed the application icon into the PE resources so Explorer, the
    // taskbar and shortcuts show it (the runtime window/tray icon is loaded
    // from the same `assets/icon.ico`).
    let icon_line = std::env::current_dir()
        .ok()
        .map(|d| d.join("assets").join("icon.ico"))
        .filter(|p| p.is_file())
        .map(|p| {
            format!(
                "1 ICON \"{}\"\n",
                p.display().to_string().replace('\\', "\\\\")
            )
        })
        .unwrap_or_default();

    let rc_source = format!(
        r#"{icon_line}#include <winres.h>

1 VERSIONINFO
FILEVERSION {a},{b},{c},{d}
PRODUCTVERSION {a},{b},{c},{d}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "080404b0"
        BEGIN
            VALUE "CompanyName", "{name}"
            VALUE "FileDescription", "{name}"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "{bin}"
            VALUE "OriginalFilename", "{bin}.exe"
            VALUE "ProductName", "{name}"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x804, 1200
    END
END
"#,
        a = v[0],
        b = v[1],
        c = v[2],
        d = v[3],
        name = name,
        bin = "IDV-Auto-Performer",
        version = version,
    );

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_path = out_dir.join("version.rc");
    // rc.exe accepts UTF-16LE with BOM for non-ASCII version strings.
    let mut utf16 = Vec::with_capacity(rc_source.len() * 2 + 2);
    utf16.extend_from_slice(&[0xFF, 0xFE]);
    for unit in rc_source.encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&rc_path, &utf16).expect("write version.rc");

    let Some(rc) = find_rc() else {
        println!("cargo:warning=未找到 rc.exe，跳过 PE 版本资源嵌入");
        return;
    };
    let res_path = out_dir.join("version.res");
    let mut cmd = Command::new(&rc);
    cmd.arg("/nologo").arg("/fo").arg(&res_path);
    for inc in find_sdk_includes() {
        cmd.arg("/I").arg(inc);
    }
    cmd.arg(&rc_path);
    match cmd.status() {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg={}", res_path.display());
        }
        Ok(status) => println!("cargo:warning=rc.exe 编译版本资源失败：{status}"),
        Err(e) => println!("cargo:warning=无法运行 rc.exe：{e}"),
    }
}
