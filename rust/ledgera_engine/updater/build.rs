//! Tells Windows who made the update helper. Without a name, a maker and a version it is an unknown
//! program that installs others, which some antivirus programs take for malware.

use std::path::Path;
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").expect("cargo sets the version");
    let numbers = ["MAJOR", "MINOR", "PATCH"]
        .map(|part| env::var(format!("CARGO_PKG_VERSION_{part}")).expect("cargo sets the version"))
        .join(",");
    let out = env::var("OUT_DIR").expect("cargo sets the output folder");
    let manifest = Path::new(&out).join("helper.manifest");
    fs::write(&manifest, MANIFEST).expect("the manifest is written");
    let manifest = manifest.display().to_string().replace('\\', "/");
    let resource = Path::new(&out).join("helper.rc");
    let text = format!(
        r#"1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Ledgera"
      VALUE "FileDescription", "Ledgera update helper"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "ledgera-update-helper"
      VALUE "OriginalFilename", "ledgera-update-helper.exe"
      VALUE "ProductName", "Ledgera"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    fs::write(&resource, text).expect("the resource script is written");
    // Only for the helper: a library of this crate also ends up in the engine's DLL.
    embed_resource::compile_for(&resource, ["ledgera-update-helper"], embed_resource::NONE)
        .manifest_required()
        .expect("the helper gets its version information");
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;
