//! 把图标、版本号和清单装进 exe。清单告诉系统：这是给 Windows 10 以上写的，自己会处理高分屏。
use std::process::Command;
use std::{env, fs, path::Path};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="AiHyo.Mio" version="1.0.0.0"/>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
  </windowsSettings></application>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=mio.ico");
    if env::var("CARGO_CFG_WINDOWS").is_err() { return; }
    let out = env::var("OUT_DIR").unwrap();
    let out = Path::new(&out);
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = format!("{},0", version.replace('.', ","));
    fs::write(out.join("mio.manifest"), MANIFEST).unwrap();
    fs::copy("mio.ico", out.join("mio.ico")).unwrap();
    let rc = format!(
        r#"#pragma code_page(65001)
1 24 "mio.manifest"
1 ICON "mio.ico"
1 VERSIONINFO FILEVERSION {numbers} PRODUCTVERSION {numbers} FILEOS 0x40004 FILETYPE 1
{{ BLOCK "StringFileInfo" {{ BLOCK "000004b0" {{ VALUE "FileDescription", "Mio" VALUE "ProductName", "Mio" VALUE "FileVersion", "{version}" VALUE "ProductVersion", "{version}" VALUE "LegalCopyright", "MIT License" VALUE "OriginalFilename", "Mio.exe" }} }} BLOCK "VarFileInfo" {{ VALUE "Translation", 0, 1200 }} }}
"#
    );
    fs::write(out.join("mio.rc"), rc).unwrap();
    let tool = format!("{}-w64-mingw32-windres", env::var("CARGO_CFG_TARGET_ARCH").unwrap());
    let ok = Command::new(tool).args(["mio.rc", "-O", "coff", "-o", "mio.res.o"]).current_dir(out).status().unwrap().success();
    assert!(ok, "windres 没成功");
    println!("cargo:rustc-link-arg-bins={}", out.join("mio.res.o").display());
}
