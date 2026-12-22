//! Bettet die gebündelte Firmware aus `firmware/` ein (erzeugt von scripts/bundle-firmware.sh).
//! Fehlt sie, baut die App trotzdem, kann dann aber nicht flashen.

use std::env;
use std::fs;
use std::path::Path;

const FILES: [(&str, &str); 9] = [
    ("RP2040_UF2", "rp2040zero.uf2"),
    ("ESP32C3_BOOTLOADER", "xiao_esp32c3_bootloader.bin"),
    ("ESP32C3_PARTITIONS", "xiao_esp32c3_partitions.bin"),
    ("ESP32C3_BOOT_APP0", "xiao_esp32c3_boot_app0.bin"),
    ("ESP32C3_APP", "xiao_esp32c3_app.bin"),
    ("ESP32C5_BOOTLOADER", "xiao_esp32c5_bootloader.bin"),
    ("ESP32C5_PARTITIONS", "xiao_esp32c5_partitions.bin"),
    ("ESP32C5_BOOT_APP0", "xiao_esp32c5_boot_app0.bin"),
    ("ESP32C5_APP", "xiao_esp32c5_app.bin"),
];

fn main() {
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("firmware");
    println!("cargo:rerun-if-changed={}", dir.display());
    let version = fs::read_to_string(dir.join("VERSION")).ok();
    let complete = version.is_some() && FILES.iter().all(|(_, f)| dir.join(f).is_file());

    let mut code = String::new();
    if complete {
        let v = version.unwrap();
        code += &format!("pub const VERSION: Option<&str> = Some({:?});\n", v.trim());
        for (name, file) in FILES {
            let path = dir.join(file);
            println!("cargo:rerun-if-changed={}", path.display());
            code += &format!(
                "pub const {name}: &[u8] = include_bytes!({:?});\n",
                path.display().to_string()
            );
        }
    } else {
        println!("cargo:warning=Keine gebündelte Firmware in app/firmware/ – scripts/bundle-firmware.sh ausführen, sonst kann die App nicht flashen");
        code += "pub const VERSION: Option<&str> = None;\n";
        for (name, _) in FILES {
            code += &format!("pub const {name}: &[u8] = &[];\n");
        }
    }
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("bundle.rs"),
        code,
    )
    .unwrap();
}
