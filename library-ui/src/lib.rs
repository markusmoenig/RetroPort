mod discover;
pub use discover::LibraryUi;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const PLATFORMS: [(&str, &str); 11] = [
    ("Commodore 64", "C64"),
    ("Amiga", "Amiga"),
    ("Game Boy", "Game Boy"),
    ("Game Boy Color", "Game Boy Color"),
    ("Game Boy Advance", "GBA"),
    ("NES", "NES"),
    ("SNES", "SNES"),
    ("Atari 2600", "Atari 2600"),
    ("Master System", "Master System"),
    ("Mega Drive / Genesis", "Mega Drive"),
    ("Game Gear", "Game Gear"),
];

#[derive(Clone, Deserialize, Serialize)]
pub struct Game {
    pub id: String,
    pub title: String,
    pub author: String,
    pub platform: String,
    pub description: String,
    pub license: String,
    pub source: String,
    pub artwork: Option<String>,
    pub artwork_credit: Option<ArtworkCredit>,
    pub rom: Rom,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub featured: bool,
}

impl Game {
    pub fn playable(&self) -> bool {
        PLATFORMS.iter().any(|(system, _)| self.platform == *system)
    }

    pub fn game_boy(&self) -> bool {
        matches!(self.platform.as_str(), "Game Boy" | "Game Boy Color")
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct ArtworkCredit {
    pub author: String,
    pub license: String,
    pub source: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Rom {
    pub url: String,
    pub size: usize,
    pub sha256: String,
    pub local: Option<String>,
}

impl Rom {
    pub fn verify(&self, bytes: &[u8]) -> Result<()> {
        ensure!(
            bytes.len() == self.size,
            "ROM size does not match the catalogue"
        );
        ensure!(
            format!("{:x}", Sha256::digest(bytes)) == self.sha256,
            "ROM checksum does not match the catalogue"
        );
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub games: Vec<Game>,
}

pub struct Artwork {
    pub size: [usize; 2],
    pub pixels: Vec<u8>,
}

pub fn decode_artwork(bytes: &[u8]) -> Result<Artwork> {
    use std::io::Cursor;

    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode()?.into_rgba8();
    Ok(Artwork {
        size: [image.width() as usize, image.height() as usize],
        pixels: image.into_raw(),
    })
}
