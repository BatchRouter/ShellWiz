pub fn pixels() -> Vec<u8> {
    let pixels: &[u8; 64 * 64 * 4] = include_bytes!("../assets/shellwiz.rgba");
    pixels.to_vec()
}
