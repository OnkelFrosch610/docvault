fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/extractor/macos_ocr.m");
        println!("cargo:rerun-if-changed=src/platform_macos.m");

        cc::Build::new()
            .file("src/extractor/macos_ocr.m")
            .file("src/platform_macos.m")
            .flag("-fobjc-arc")
            .compile("docvault_macos_native");

        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=Cocoa");
        println!("cargo:rustc-link-lib=framework=CoreGraphics");
        println!("cargo:rustc-link-lib=framework=CoreText");
        println!("cargo:rustc-link-lib=framework=PDFKit");
        println!("cargo:rustc-link-lib=framework=Vision");
        println!("cargo:rustc-link-lib=framework=LocalAuthentication");
    }

    tauri_build::build()
}
