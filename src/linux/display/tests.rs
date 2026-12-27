use super::*;

fn placement(crtc: u32, x: i16, y: i16, width: u16, height: u16) -> Placement {
    Placement {
        crtc,
        x,
        y,
        width,
        height,
    }
}

#[test]
fn neighbors_stay_adjacent_and_others_stay_put() {
    let layout = [
        placement(1, 0, 0, 1920, 1080),
        placement(2, 1920, 0, 1280, 1024),
        placement(3, 0, 1080, 1920, 1080),
    ];
    let smaller = rearrange(&layout, 1, 1280, 720);
    assert_eq!(smaller[0], placement(1, 0, 0, 1280, 720));
    assert_eq!(smaller[1], placement(2, 1280, 0, 1280, 1024));
    assert_eq!(smaller[2], placement(3, 0, 720, 1920, 1080));
    assert_eq!(extent(&smaller), (2560, 1800));
    assert_eq!(rearrange(&layout, 9, 800, 600), layout);
}

#[test]
fn refresh_rate_follows_the_timing() {
    let mode = randr::ModeInfo {
        id: 1,
        width: 1920,
        height: 1080,
        dot_clock: 148_500_000,
        hsync_start: 0,
        hsync_end: 0,
        htotal: 2200,
        hskew: 0,
        vsync_start: 0,
        vsync_end: 0,
        vtotal: 1125,
        name_len: 0,
        mode_flags: randr::ModeFlag::default(),
    };
    assert_eq!(hz(&mode), 60);
    let turned = state_of(&mode, randr::Rotation::ROTATE90.into());
    assert_eq!(turned.mode.resolution.width, 1080);
}

#[test]
fn external_monitors_are_named_from_their_edid() {
    let mut edid = vec![0_u8; 128];
    edid[72..90].copy_from_slice(b"\0\0\0\xfc\0Test Panel\n  ");
    assert_eq!(friendly_name("HDMI-1", &edid), "Test Panel");
    assert_eq!(friendly_name("eDP-1", &edid), "Built-in display");
    assert_eq!(friendly_name("DP-2", &[]), "");
}
