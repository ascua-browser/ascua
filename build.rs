//! Incrusta en el ejecutable el icono y los datos de versión de Windows.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/ascua.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // La versión de archivo y de producto salen de la del paquete.
    winresource::WindowsResource::new()
        .set_icon("assets/ascua.ico")
        .set("ProductName", "Ascua")
        .set("FileDescription", "Ascua Browser")
        .compile()
        .expect("no se pudieron incrustar los recursos de Windows");
}
