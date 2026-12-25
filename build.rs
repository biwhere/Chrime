fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=assets/chrime.ico");
        println!("cargo:rerun-if-changed=assets/chrime.manifest");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/chrime.ico");
        res.set_manifest_file("assets/chrime.manifest");
        res.set("ProductName", "Chrime Browser");
        res.set("FileDescription", "Chrime V2 Browser");
        res.set("OriginalFilename", "chrime.exe");
        res.set("LegalCopyright", "Chrime Browser");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to embed Windows resources: {}", e);
        }
    }
}
