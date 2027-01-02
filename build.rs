//! Incrusta en el ejecutable el icono y los datos de versión de Windows.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // El icono se regenera con scripts/marca.ps1.
    println!("cargo:rerun-if-changed=assets/ascua.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // La versión de archivo y de producto salen de la del paquete.
    winresource::WindowsResource::new()
        .set_manifest(MANIFIESTO)
        .set_icon("assets/ascua.ico")
        .set("ProductName", "Ascua")
        .set("FileDescription", "Ascua Browser")
        .compile()
        .expect("no se pudieron incrustar los recursos de Windows");
}

/// Sin `supportedOS`, Windows no crea ventanas hijas en capas (la máscara de la
/// esquina, ver `esquina.rs`). No declara nada de DPI a propósito: la
/// conciencia la sigue fijando winit al arrancar. `asInvoker` evita que Windows
/// adivine que el ejecutable necesita elevación.
const MANIFIESTO: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <!-- Windows 10 y 11 -->
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;
