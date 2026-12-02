use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_SCREENSHOT_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Serialize)]
struct Catalogue {
    schema_version: u32,
    games: Vec<Game>,
}

#[derive(Serialize)]
struct Game {
    id: String,
    platform: &'static str,
    artwork: String,
    #[serde(flatten)]
    metadata: Metadata,
    #[serde(skip)]
    screenshot: PathBuf,
    #[serde(skip)]
    folder: PathBuf,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    title: String,
    author: String,
    description: String,
    license: String,
    source: String,
    artwork_credit: ArtworkCredit,
    rom: Rom,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    genre: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    featured: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ArtworkCredit {
    author: String,
    license: String,
    source: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rom {
    url: String,
    size: usize,
    sha256: String,
    #[serde(default, skip_serializing)]
    file: Option<String>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    local: Option<String>,
}

/// Generate the v1 public feed and return asset paths for embedding.
pub fn generate(games_dir: &Path, output: &Path) -> Result<Vec<String>> {
    let mut games = Vec::new();
    let mut ids = HashSet::new();
    for system in subdirectories(games_dir)? {
        let code = directory_name(&system)?;
        let platform = match code {
            "gb" => "Game Boy",
            "gbc" => "Game Boy Color",
            "gba" => "Game Boy Advance",
            "nes" => "NES",
            "snes" => "SNES",
            "c64" => "Commodore 64",
            "amiga" => "Amiga",
            "atari2600" => "Atari 2600",
            "mastersystem" => "Master System",
            "megadrive" => "Mega Drive / Genesis",
            "gamegear" => "Game Gear",
            _ => bail!("Unknown system folder {}", system.display()),
        };
        for folder in subdirectories(&system)? {
            let id = directory_name(&folder)?;
            let game = read_game(&folder, id, platform)
                .with_context(|| format!("Read {}", folder.display()))?;
            ensure!(ids.insert(game.id.clone()), "Duplicate game ID {}", game.id);
            games.push(game);
        }
    }
    ensure!(
        (1..=256).contains(&games.len()),
        "The v1 catalogue supports 1–256 games"
    );
    let catalogue = Catalogue {
        schema_version: 1,
        games,
    };
    let mut json = serde_json::to_string_pretty(&catalogue)?;
    json.push('\n');
    ensure!(json.len() <= 256 * 1024, "The v1 catalogue exceeds 256 KiB");

    let v1 = output.join("v1");
    fs::create_dir_all(v1.join("artwork"))?;
    let mut files = Vec::new();
    for game in &catalogue.games {
        fs::copy(&game.screenshot, v1.join(&game.artwork))?;
        files.push(game.artwork.clone());
        if let (Some(file), Some(local)) = (&game.metadata.rom.file, &game.metadata.rom.local) {
            fs::create_dir_all(v1.join("roms"))?;
            fs::copy(game.folder.join(file), v1.join(local))?;
            files.push(local.clone());
        }
        for entry in fs::read_dir(&game.folder)? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_str().is_some_and(|name| {
                name.starts_with("LICENSE")
                    || name == "NOTICE.md"
                    || name.ends_with("-source.tar.gz")
            }) && entry.file_type()?.is_file()
            {
                let directory = v1.join("licenses").join(&game.id);
                fs::create_dir_all(&directory)?;
                fs::copy(entry.path(), directory.join(name))?;
            }
        }
    }
    fs::write(v1.join("catalog.json"), json)?;
    Ok(files)
}

fn read_game(folder: &Path, id: &str, platform: &'static str) -> Result<Game> {
    ensure!(
        (1..=64).contains(&id.len())
            && id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
        "Use a lowercase game ID with letters, digits, and hyphens"
    );
    let source = fs::read_to_string(folder.join("game.toml")).context("Read game.toml")?;
    let mut metadata: Metadata = toml::from_str(&source).context("Parse game.toml")?;
    ensure!(metadata.genre.len() <= 40, "Genre must fit within 40 bytes");
    for (name, value, max) in [
        ("title", &metadata.title, 90),
        ("author", &metadata.author, 120),
        ("description", &metadata.description, 240),
        ("license", &metadata.license, 160),
        (
            "artwork credit author",
            &metadata.artwork_credit.author,
            120,
        ),
        (
            "artwork credit licence",
            &metadata.artwork_credit.license,
            160,
        ),
    ] {
        ensure!(
            !value.trim().is_empty() && value.len() <= max,
            "Invalid {name}"
        );
    }
    for value in [
        &metadata.source,
        &metadata.artwork_credit.source,
        &metadata.rom.url,
    ] {
        ensure!(
            value.starts_with("https://") && value.len() > 8,
            "Expected an HTTPS URL: {value}"
        );
    }
    ensure!(
        metadata.rom.size > 0
            && metadata.rom.sha256.len() == 64
            && metadata
                .rom
                .sha256
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
        "Provide the exact byte size and lowercase SHA-256 for the game build"
    );
    if matches!(platform, "Game Boy" | "Game Boy Color") {
        ensure!(
            (0x150..=8 * 1024 * 1024).contains(&metadata.rom.size),
            "Invalid Game Boy ROM size"
        );
    }
    if let Some(file) = &metadata.rom.file {
        let allowed = match platform {
            "Game Boy" | "Game Boy Color" => &["gb", "gbc"][..],
            "Game Boy Advance" => &["gba"][..],
            "NES" => &["nes"][..],
            "SNES" => &["sfc", "smc"][..],
            "Commodore 64" => &["prg", "d64", "crt"][..],
            "Atari 2600" => &["a26", "bin"][..],
            "Master System" => &["sms"][..],
            "Mega Drive / Genesis" => &["md", "gen", "smd", "bin"][..],
            "Game Gear" => &["gg"][..],
            _ => &["adf"][..],
        };
        let extension = Path::new(file).extension().and_then(|ext| ext.to_str());
        ensure!(
            file.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
                && extension.is_some_and(|ext| allowed.contains(&ext)),
            "Invalid local ROM filename for {platform}"
        );
        let path = folder.join(file);
        let properties = fs::symlink_metadata(&path).context("Find the local ROM")?;
        ensure!(
            properties.is_file()
                && properties.len() == metadata.rom.size as u64
                && properties.len() <= 8 * 1024 * 1024,
            "Local ROM size does not match the catalogue"
        );
        let bytes = fs::read(path)?;
        ensure!(
            format!("{:x}", Sha256::digest(bytes)) == metadata.rom.sha256,
            "Local ROM SHA-256 does not match the catalogue"
        );
        metadata.rom.local = extension.map(|ext| format!("roms/{id}.{ext}"));
    }

    let screenshot = folder.join("screenshot.png");
    let properties = fs::symlink_metadata(&screenshot).context("Find screenshot.png")?;
    ensure!(
        properties.is_file() && properties.len() <= MAX_SCREENSHOT_BYTES,
        "Screenshot must be a PNG file up to 2 MiB"
    );
    ensure!(
        fs::read(&screenshot)?.starts_with(b"\x89PNG\r\n\x1a\n"),
        "Invalid screenshot.png"
    );

    Ok(Game {
        id: id.to_owned(),
        platform,
        artwork: format!("artwork/{id}.png"),
        metadata,
        screenshot,
        folder: folder.to_owned(),
    })
}

fn subdirectories(path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && !entry.file_name().to_string_lossy().starts_with('.') {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

fn directory_name(path: &Path) -> Result<&str> {
    path.file_name()
        .and_then(|name| name.to_str())
        .context("Invalid folder name")
}
