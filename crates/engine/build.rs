fn main() {
    println!("cargo:rerun-if-changed=cpp");
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .file("cpp/engine.cpp")
        .flags(["/O2", "/Gy", "/GR-", "/utf-8", "/W4", "/WX", "/guard:cf"])
        .compile("acengine");
    println!("cargo:rustc-link-lib=user32");
}
