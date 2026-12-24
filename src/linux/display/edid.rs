//! The name a monitor gives itself.

use super::*;

/// The monitor name from its EDID, or an empty string.
fn monitor_name(edid: &[u8]) -> String {
    // Four 18-byte descriptors follow the 54-byte base block.
    let Some(descriptors) = edid.get(54..126) else {
        return String::new();
    };
    let text = |tag: u8| {
        descriptors
            .as_chunks::<18>()
            .0
            .iter()
            .find(|block| block[..3] == [0, 0, 0] && block[3] == tag)
            .map(|block| {
                block[5..]
                    .iter()
                    .take_while(|&&byte| byte != b'\n' && byte != 0)
                    .filter(|byte| byte.is_ascii_graphic() || **byte == b' ')
                    .map(|&byte| char::from(byte))
                    .collect::<String>()
                    .trim()
                    .to_owned()
            })
    };
    text(0xFC).unwrap_or_default()
}

pub(super) fn friendly_name(device: &str, edid: &[u8]) -> String {
    let built_in = ["eDP", "LVDS", "DSI"]
        .iter()
        .any(|prefix| device.starts_with(prefix));
    if built_in {
        "Built-in display".into()
    } else {
        monitor_name(edid)
    }
}

pub(super) fn edid(server: &Server, output: randr::Output) -> Vec<u8> {
    server
        .connection
        .randr_get_output_property(output, server.edid, AtomEnum::ANY, 0, 64, false, false)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.data)
        .unwrap_or_default()
}
