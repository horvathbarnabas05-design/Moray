fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=ui/icon.ico");
    winresource::WindowsResource::new().set_icon("ui/icon.ico").set("ProductName", "Hellbender").compile()
}
