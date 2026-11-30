use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

/// Sentinel values the renderer maps to the active theme's foreground/background.
pub const DEFAULT_FG: u32 = 0x0100_0000;
pub const DEFAULT_BG: u32 = 0x0200_0000;

/// Resolves a cell color to `0xRRGGBB`, a theme sentinel or `0x03_0000NN` for ANSI index `NN` (0–15),
/// so the UI theme controls the 16-color palette while 256-color and truecolor stay exact.
pub fn resolve(colors: &Colors, color: Color) -> u32 {
    let index = match color {
        Color::Spec(rgb) => return pack(rgb),
        Color::Indexed(i) => i as usize,
        Color::Named(named) => named as usize,
    };
    if let Some(rgb) = colors[index] {
        return pack(rgb);
    }
    match index {
        0..=15 => ansi(index as u8),
        16..=255 => palette_256(index as u8),
        i if i == NamedColor::Background as usize => DEFAULT_BG,
        i if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize).contains(&i) => {
            ansi((i - NamedColor::DimBlack as usize) as u8) | DIM_BIT
        }
        i if i == NamedColor::DimForeground as usize => DEFAULT_FG | DIM_BIT,
        _ => DEFAULT_FG,
    }
}

/// Marks a themed color that must be rendered dimmed.
pub const DIM_BIT: u32 = 0x1000_0000;

pub fn ansi(index: u8) -> u32 {
    0x0300_0000 | index as u32
}

pub fn is_themed(color: u32) -> bool {
    color & 0x0f00_0000 != 0
}

fn palette_256(i: u8) -> u32 {
    match i {
        16..=231 => {
            let v = i - 16;
            let level = |x: u8| if x == 0 { 0 } else { 55 + x as u32 * 40 };
            (level(v / 36) << 16) | (level((v / 6) % 6) << 8) | level(v % 6)
        }
        _ => {
            let g = 8 + (i as u32 - 232) * 10;
            (g << 16) | (g << 8) | g
        }
    }
}

fn pack(rgb: Rgb) -> u32 {
    ((rgb.r as u32) << 16) | ((rgb.g as u32) << 8) | rgb.b as u32
}

pub fn dim_rgb(color: u32) -> u32 {
    if is_themed(color) {
        return color | DIM_BIT;
    }
    let scale = |x: u32| x * 2 / 3;
    (scale(color >> 16 & 0xff) << 16) | (scale(color >> 8 & 0xff) << 8) | scale(color & 0xff)
}
