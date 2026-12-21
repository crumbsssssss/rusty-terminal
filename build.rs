//! Puts Velora's logo (assets/velora.ico) inside the .exe, so Explorer and the desktop show it.
//! Windows keeps icons in a "resource" (.res) file that the linker adds to the program; this writes
//! one by hand, so no extra tools are needed.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=assets/velora.ico");
    // Only Windows programs made with Microsoft's linker take a .res file like this.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let ico = std::fs::read("assets/velora.ico").expect("assets/velora.ico is missing");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;

    let mut res = Vec::new();
    resource(&mut res, 0, 0, 0, &[]); // a .res file starts with an empty entry
    let mut group = vec![0, 0, 1, 0, count as u8, 0]; // the list of sizes ("group icon")
    for i in 0..count {
        let entry = &ico[6 + 16 * i..6 + 16 * (i + 1)];
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        resource(&mut res, 3, i as u16 + 1, 0x1010, &ico[offset..offset + size]); // 3 = one icon image
        group.extend(&entry[..12]); // width, height, colours, reserved, planes, bits, bytes
        group.extend((i as u16 + 1).to_le_bytes()); // which image
    }
    resource(&mut res, 14, 1, 0x1030, &group); // 14 = the group icon, number 1: the program's icon

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("velora.res");
    std::fs::write(&out, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

/// One entry of a .res file: a header saying its type and number, then its data, padded to 4 bytes.
fn resource(res: &mut Vec<u8>, kind: u16, name: u16, flags: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes()); // header size
    res.extend([0xFF, 0xFF]);
    res.extend(kind.to_le_bytes());
    res.extend([0xFF, 0xFF]);
    res.extend(name.to_le_bytes());
    res.extend(0u32.to_le_bytes()); // data version
    res.extend(flags.to_le_bytes());
    res.extend(0x0409u16.to_le_bytes()); // English (US)
    res.extend(0u32.to_le_bytes()); // version
    res.extend(0u32.to_le_bytes()); // characteristics
    res.extend(data);
    while res.len() % 4 != 0 {
        res.push(0);
    }
}
