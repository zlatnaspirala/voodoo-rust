/// Procedural 8x4 RGBA8 sprite-sheet atlas (512x256, 64x64 per frame)
/// for Pseudo-2D spritesheet rendering & alpha-cutout depth testing.
pub fn generate_default_sprite_atlas() -> (u32, u32, Vec<u8>) {
    const W: usize = 512;
    const H: usize = 256;
    const CELL: usize = 64;
    let mut data = vec![0_u8; W * H * 4];

    let mut set_px = |gx: i32, gy: i32, rgba: [u8; 4]| {
        if gx >= 0 && gx < W as i32 && gy >= 0 && gy < H as i32 {
            let idx = (gy as usize * W + gx as usize) * 4;
            data[idx] = rgba[0];
            data[idx + 1] = rgba[1];
            data[idx + 2] = rgba[2];
            data[idx + 3] = rgba[3];
        }
    };

    let draw_rect = |set_px: &mut dyn FnMut(i32, i32, [u8; 4]),
                     x0: i32,
                     y0: i32,
                     rw: i32,
                     rh: i32,
                     rgba: [u8; 4]| {
        for yy in y0..(y0 + rh) {
            for xx in x0..(x0 + rw) {
                set_px(xx, yy, rgba);
            }
        }
    };

    let draw_disc = |set_px: &mut dyn FnMut(i32, i32, [u8; 4]),
                     cx: i32,
                     cy: i32,
                     rx: f32,
                     ry: f32,
                     rgba: [u8; 4]| {
        let rxi = rx.ceil() as i32 + 1;
        let ryi = ry.ceil() as i32 + 1;
        for dy in -ryi..=ryi {
            for dx in -rxi..=rxi {
                let nx = dx as f32 / rx.max(0.5);
                let ny = dy as f32 / ry.max(0.5);
                if nx * nx + ny * ny <= 1.0 {
                    set_px(cx + dx, cy + dy, rgba);
                }
            }
        }
    };

    // Row 0 (frames 0..7): Hero Cyber-Knight 8-frame idle/run cycle
    for f in 0..8 {
        let ox = (f * CELL) as i32;
        let oy = 0_i32;
        let phase = (f as f32 / 8.0) * std::f32::consts::TAU;
        let bob = (phase * 2.0).sin().round() as i32 * 2;
        let stride = (phase.sin() * 9.0).round() as i32;
        let arm_swing = (phase.cos() * 7.0).round() as i32;

        // Legs with boots
        draw_rect(&mut set_px, ox + 24 + stride, oy + 42, 6, 16, [45, 58, 92, 255]);
        draw_rect(&mut set_px, ox + 24 + stride, oy + 54, 9, 6, [215, 130, 42, 255]);
        draw_rect(&mut set_px, ox + 34 - stride, oy + 42, 6, 16, [32, 42, 70, 255]);
        draw_rect(&mut set_px, ox + 34 - stride, oy + 54, 9, 6, [185, 105, 32, 255]);

        // Flowing cape
        let cape_wave = (phase.sin() * 4.0).round() as i32;
        draw_rect(&mut set_px, ox + 12 + cape_wave / 2, oy + 24 + bob, 11, 20, [196, 44, 68, 255]);

        // Armor torso + chest core
        draw_rect(&mut set_px, ox + 22, oy + 22 + bob, 20, 22, [68, 138, 232, 255]);
        draw_rect(&mut set_px, ox + 26, oy + 26 + bob, 12, 12, [130, 215, 255, 255]);
        draw_rect(&mut set_px, ox + 29, oy + 29 + bob, 6, 6, [245, 252, 255, 255]);

        // Helmet + visor + plume
        draw_rect(&mut set_px, ox + 21, oy + 8 + bob, 22, 16, [212, 224, 244, 255]);
        draw_rect(&mut set_px, ox + 26, oy + 13 + bob, 15, 5, [30, 240, 255, 255]);
        draw_rect(&mut set_px, ox + 26, oy + 4 + bob, 10, 5, [235, 65, 90, 255]);

        // Swinging arm & energy blade
        draw_rect(&mut set_px, ox + 36 + arm_swing / 2, oy + 25 + bob, 8, 12, [190, 205, 230, 255]);
        draw_rect(&mut set_px, ox + 42 + arm_swing / 2, oy + 18 + bob, 4, 18, [120, 255, 220, 255]);
    }

    // Row 1 (frames 8..15): Spinning Gold Coin / Gem 8-frame cycle
    for f in 0..8 {
        let ox = (f * CELL) as i32;
        let oy = CELL as i32;
        let phase = (f as f32 / 8.0) * std::f32::consts::PI;
        let rx = (phase.cos().abs() * 19.0).max(4.0);
        let cx = ox + 32;
        let cy = oy + 32;
        draw_disc(&mut set_px, cx, cy, rx + 2.0, 22.0, [175, 108, 18, 255]);
        draw_disc(&mut set_px, cx, cy, rx, 20.0, [252, 204, 48, 255]);
        draw_disc(&mut set_px, cx - 2, cy - 3, (rx * 0.55).max(1.5), 11.0, [255, 245, 165, 255]);
        draw_rect(&mut set_px, cx - 1, cy - 8, 2, 16, [255, 255, 230, 255]);
    }

    // Row 2 (frames 16..23): Emerald Slime Enemy 8-frame squash & bounce
    for f in 0..8 {
        let ox = (f * CELL) as i32;
        let oy = (CELL * 2) as i32;
        let phase = (f as f32 / 8.0) * std::f32::consts::TAU;
        let squash = phase.sin();
        let rx = 20.0 + squash * 5.0;
        let ry = 16.0 - squash * 4.5;
        let cy = oy + 42 + (squash * 4.0).round() as i32;
        let cx = ox + 32;
        draw_disc(&mut set_px, cx, cy, rx + 2.0, ry + 2.0, [24, 96, 56, 255]);
        draw_disc(&mut set_px, cx, cy, rx, ry, [52, 224, 128, 255]);
        draw_disc(&mut set_px, cx - 4, cy - 4, rx * 0.45, ry * 0.4, [155, 255, 196, 255]);
        // Glowing eyes
        draw_rect(&mut set_px, cx - 9, cy - 4, 5, 6, [18, 28, 32, 255]);
        draw_rect(&mut set_px, cx + 4, cy - 4, 5, 6, [18, 28, 32, 255]);
        draw_rect(&mut set_px, cx - 8, cy - 3, 2, 2, [255, 255, 255, 255]);
        draw_rect(&mut set_px, cx + 5, cy - 3, 2, 2, [255, 255, 255, 255]);
    }

    // Row 3 (frames 24..31): Pseudo-2D tiles (24..26) + Animated Torch (27..30) + Goal Banner (31)
    // Frame 24: Stone brick tile
    {
        let ox = 0;
        let oy = (CELL * 3) as i32;
        draw_rect(&mut set_px, ox, oy, 64, 64, [72, 82, 98, 255]);
        for row in 0..4 {
            let y = oy + row * 16;
            draw_rect(&mut set_px, ox, y, 64, 2, [38, 44, 54, 255]);
            let shift = if row % 2 == 0 { 0 } else { 16 };
            for col in 0..3 {
                let x = ox + (col * 32 + shift) % 64;
                draw_rect(&mut set_px, x, y, 2, 16, [38, 44, 54, 255]);
                draw_rect(&mut set_px, x + 3, y + 3, 24, 2, [108, 120, 142, 255]);
            }
        }
    }
    // Frame 25: Grass-topped earth tile
    {
        let ox = CELL as i32;
        let oy = (CELL * 3) as i32;
        draw_rect(&mut set_px, ox, oy + 14, 64, 50, [118, 76, 48, 255]);
        draw_rect(&mut set_px, ox, oy, 64, 16, [54, 182, 74, 255]);
        draw_rect(&mut set_px, ox, oy, 64, 5, [118, 232, 110, 255]);
        for p in (0..64).step_by(8) {
            draw_rect(&mut set_px, ox + p, oy + 14, 4, 6, [44, 142, 58, 255]);
        }
    }
    // Frame 26: Golden crate tile
    {
        let ox = (CELL * 2) as i32;
        let oy = (CELL * 3) as i32;
        draw_rect(&mut set_px, ox, oy, 64, 64, [186, 128, 46, 255]);
        draw_rect(&mut set_px, ox + 4, oy + 4, 56, 56, [224, 164, 68, 255]);
        draw_rect(&mut set_px, ox + 10, oy + 10, 44, 44, [164, 108, 36, 255]);
        for i in 10..50 {
            set_px(ox + i, oy + i, [242, 192, 92, 255]);
            set_px(ox + i, oy + 63 - i, [242, 192, 92, 255]);
        }
    }
    // Frames 27..30: Animated Torch Flame
    for f in 0..4 {
        let ox = ((3 + f) * CELL) as i32;
        let oy = (CELL * 3) as i32;
        let sway = ((f as f32 * 1.6).sin() * 4.0).round() as i32;
        draw_rect(&mut set_px, ox + 29, oy + 32, 6, 28, [120, 74, 38, 255]);
        draw_rect(&mut set_px, ox + 26, oy + 30, 12, 5, [86, 94, 108, 255]);
        draw_disc(&mut set_px, ox + 32 + sway / 2, oy + 22, 11.0, 14.0, [255, 98, 22, 255]);
        draw_disc(&mut set_px, ox + 32 + sway, oy + 20, 7.0, 10.0, [255, 196, 48, 255]);
        draw_disc(&mut set_px, ox + 32 + sway, oy + 22, 3.5, 5.5, [255, 252, 210, 255]);
    }
    // Frame 31: Portal / Checkpoint Banner
    {
        let ox = (CELL * 7) as i32;
        let oy = (CELL * 3) as i32;
        draw_rect(&mut set_px, ox + 12, oy + 6, 6, 56, [205, 214, 228, 255]);
        draw_rect(&mut set_px, ox + 18, oy + 10, 36, 24, [138, 72, 245, 255]);
        draw_rect(&mut set_px, ox + 24, oy + 15, 24, 14, [82, 232, 255, 255]);
    }

    (W as u32, H as u32, data)
}
