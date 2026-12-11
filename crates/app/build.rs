use std::path::PathBuf;

fn main() {
    // Bağlanan DLL'ler yalnızca System32'den yüklensin: exe'nin yanına (ör.
    // İndirilenler klasörüne) bırakılan sahte `dwrite.dll` çalışmasın.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    // Kaynak dosyası üretilir: sürüm bilgisi Cargo.toml ile aynı kalır.
    let env = |name: &str| std::env::var(name).expect("cargo sets this");
    let dir = env("CARGO_MANIFEST_DIR").replace('\\', "/");
    let version = env("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    let rc = format!(
        r#"1 ICON "{dir}/icon.ico"
1 24 "{dir}/app.manifest"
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
      VALUE "FileDescription", "UMTClicker"
      VALUE "FileVersion", "{version}"
      VALUE "ProductName", "UMTClicker"
      VALUE "ProductVersion", "{version}"
      VALUE "LegalCopyright", "MIT"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let out = PathBuf::from(env("OUT_DIR")).join("app.rc");
    std::fs::write(&out, rc).expect("write resource file");
    // Manifest zorunlu: DPI farkındalığı ve ortak denetimler v6.
    embed_resource::compile(out, embed_resource::NONE)
        .manifest_required()
        .expect("resource compiler");
}
