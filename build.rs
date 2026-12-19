fn main() {
    println!("cargo:rerun-if-changed=black.ico");
    println!("cargo:rerun-if-changed=white.ico");
    println!("cargo:rerun-if-changed=Skysum.ico");
    winresource::WindowsResource::new()
        .set("ProductName", "Skysum")
        .set("FileDescription", "Skysum")
        .set_icon("Skysum.ico")
        .set_icon_with_id("white.ico", "2")
        .set_icon_with_id("black.ico", "3")
        .compile()
        .unwrap();
}
