fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/tabpilot.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/tabpilot.ico")
            .set("ProductName", "TabPilot")
            .set("FileDescription", "TabPilot browser remote")
            .set("OriginalFilename", "TabPilot.exe")
            .compile()
            .expect("Failed to embed TabPilot resources");
    }
}
