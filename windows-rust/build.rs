// On Windows the app's EXE gets an icon and version details. The resource script is compiled with
// llvm-rc (from the LLVM in ~/rust-toolchain, or RC=...) and handed to the linker; nothing else is needed.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=res/voiceroom-native.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ico = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("res/voiceroom-native.ico");
    let v = env::var("CARGO_PKG_VERSION").unwrap();
    let mut n: Vec<&str> = v.split('.').collect();
    n.resize(4, "0");
    let (commas, dots) = (n.join(","), n.join("."));
    let rc = format!(
        r#"1 ICON "{ico}"
1 VERSIONINFO
FILEVERSION {commas}
PRODUCTVERSION {commas}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "entrosana"
      VALUE "FileDescription", "Voice Room (native)"
      VALUE "FileVersion", "{dots}"
      VALUE "InternalName", "VoiceRoomNative"
      VALUE "LegalCopyright", "(c) entrosana"
      VALUE "OriginalFilename", "VoiceRoomNative.exe"
      VALUE "ProductName", "Voice Room (native)"
      VALUE "ProductVersion", "{dots}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        ico = ico.display().to_string().replace('\\', "/")
    );
    let script = out.join("app.rc");
    let res = out.join("app.res");
    fs::write(&script, rc).unwrap();
    let tool = env::var("RC").unwrap_or_else(|_| "llvm-rc".into());
    match Command::new(&tool).arg("/no-preprocess").arg("/fo").arg(&res).arg(&script).status() {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bin=voiceroom={}", res.display()),
        other => println!("cargo:warning=the EXE gets no icon or version details: {tool} did not run ({other:?})"),
    }
}
