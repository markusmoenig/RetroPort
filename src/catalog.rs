use std::{
    collections::HashSet,
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use url::Url;

use retroport_emulation::MAX_STATE_BYTES;
pub use retroport_library_ui::{Artwork, Game};
use retroport_library_ui::{Manifest, decode_artwork};

#[cfg(test)]
pub const BUNDLED_ROM: &[u8] = include_bytes!("../games/gb/tobutobugirl/tobu.gb");
const BUNDLED_CATALOGUE: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/catalogue/v1/catalog.json"));
const BUNDLED_FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/catalogue_files.rs"));
const CATALOG_BYTES: usize = 256 * 1024;
const ROM_BYTES: usize = 8 * 1024 * 1024;
const ARTWORK_BYTES: usize = 2 * 1024 * 1024;

fn bundled_rom(game: &Game) -> Option<&'static [u8]> {
    let prefix = format!("roms/{}.", game.id);
    let (_, bytes) = BUNDLED_FILES
        .iter()
        .find(|(name, _)| name.starts_with(&prefix))?;
    game.rom.verify(bytes).ok().map(|()| *bytes)
}

pub fn bundled_artwork(game: &Game) -> Option<Artwork> {
    let path = game.artwork.as_deref()?;
    let (_, bytes) = BUNDLED_FILES.iter().find(|(name, _)| *name == path)?;
    decode_artwork(bytes).ok()
}

pub fn bundled_catalogue() -> Result<Vec<Game>> {
    let games = decode(BUNDLED_CATALOGUE, None)?.games;
    ensure!(!games.is_empty(), "The bundled catalogue is empty");
    Ok(games)
}

pub fn merge_catalogue(games: &mut Vec<Game>, incoming: Vec<Game>) {
    for game in incoming {
        if let Some(existing) = games.iter_mut().find(|existing| existing.id == game.id) {
            *existing = game;
        } else {
            games.push(game);
        }
    }
}

#[derive(Clone)]
pub struct Store {
    data: PathBuf,
    cache: PathBuf,
}

impl Store {
    pub fn open() -> Result<Self> {
        if let Some(root) = env::var_os("RETROPORT_DATA_DIR") {
            return Ok(Self::at(Path::new(&root)));
        }
        let home = PathBuf::from(env::var_os("HOME").context("Find your home directory")?);
        Ok(Self {
            data: home.join("Library/Application Support/RetroPort"),
            cache: home.join("Library/Caches/RetroPort"),
        })
    }

    pub fn at(root: &Path) -> Self {
        Self {
            data: root.join("data"),
            cache: root.join("cache"),
        }
    }

    pub fn cached_catalogue(&self, url: &Url) -> Result<Vec<Game>> {
        let path = self.catalogue_path(url);
        match read_optional(&path, CATALOG_BYTES)? {
            Some(bytes) => Ok(decode(&bytes, Some(url))?.games),
            None => Ok(Vec::new()),
        }
    }

    pub fn refresh_catalogue(&self, url: &Url) -> Result<Vec<Game>> {
        let bytes = download(url, CATALOG_BYTES).context("Fetch the online catalogue")?;
        let manifest = decode(&bytes, Some(url))?;
        atomic_write(&self.catalogue_path(url), &bytes)?;
        Ok(manifest.games)
    }

    pub fn artwork(&self, game: &Game) -> Result<Option<Artwork>> {
        if let Some(artwork) = bundled_artwork(game) {
            return Ok(Some(artwork));
        }
        let Some(url) = game.artwork.as_deref() else {
            return Ok(None);
        };
        let url = checked_url(url)?;
        let path = self
            .cache
            .join("artwork")
            .join(format!("{}.png", hash(url.as_str().as_bytes())));
        if let Some(bytes) = read_optional(&path, ARTWORK_BYTES)?
            && let Ok(artwork) = decode_artwork(&bytes)
        {
            return Ok(Some(artwork));
        }
        let bytes = download(&url, ARTWORK_BYTES)?;
        let artwork = decode_artwork(&bytes)?;
        atomic_write(&path, &bytes)?;
        Ok(Some(artwork))
    }

    pub fn rom(&self, game: &Game) -> Result<Vec<u8>> {
        if let Some(bytes) = bundled_rom(game) {
            return Ok(bytes.to_vec());
        }
        let path = self.rom_path(game);
        if let Some(bytes) = read_optional(&path, ROM_BYTES)?
            && game.rom.verify(&bytes).is_ok()
        {
            return Ok(bytes);
        }
        let bytes = download(&checked_url(&game.rom.url)?, game.rom.size)
            .with_context(|| format!("Download {}", game.title))?;
        game.rom.verify(&bytes)?;
        atomic_write(&path, &bytes)?;
        Ok(bytes)
    }

    pub fn prepare_content(&self, game: &Game, bytes: &[u8]) -> Result<PathBuf> {
        // Disk paths are included in Amiga save states, so keep the path stable between sessions.
        let url = checked_url(&game.rom.url)?;
        let filename = url
            .path_segments()
            .and_then(|mut path| path.next_back())
            .unwrap_or_default();
        let extension = Path::new(game.rom.local.as_deref().unwrap_or(filename))
            .extension()
            .and_then(|ext| ext.to_str())
            .filter(|ext| !ext.is_empty() && ext.bytes().all(|byte| byte.is_ascii_alphanumeric()))
            .context("Game file has an invalid extension")?;
        let path = self
            .data
            .join("content")
            .join(&game.rom.sha256)
            .join(format!("{}.{}", game.id, extension.to_ascii_lowercase()));
        if !path.is_file() || fs::read(&path)? != bytes {
            atomic_write(&path, bytes)?;
        }
        Ok(path)
    }

    pub fn emulator_directory(&self, emulator: &str) -> Result<PathBuf> {
        let path = self.data.join("emulators").join(emulator);
        fs::create_dir_all(&path)?;
        Ok(path)
    }

    pub fn can_continue(&self, game: &Game) -> bool {
        self.state_path(game).is_file()
    }

    pub fn load_state(&self, game: &Game) -> Result<Option<Vec<u8>>> {
        read_optional(&self.state_path(game), MAX_STATE_BYTES)
    }

    pub fn save_state(&self, game: &Game, state: &[u8]) -> Result<()> {
        atomic_write(&self.state_path(game), state).context("Save game progress")
    }

    fn catalogue_path(&self, url: &Url) -> PathBuf {
        self.cache
            .join("catalogues")
            .join(format!("{}.json", hash(url.as_str().as_bytes())))
    }

    fn rom_path(&self, game: &Game) -> PathBuf {
        self.cache
            .join("roms")
            .join(format!("{}.gb", game.rom.sha256))
    }

    fn state_path(&self, game: &Game) -> PathBuf {
        let core = retroport_emulation::core_name(&game.platform).unwrap_or("unknown");
        let version = if game.game_boy() {
            retroport_emulation::SAMEBOY_VERSION
        } else {
            "1"
        };
        self.data
            .join("saves")
            .join(&game.id)
            .join(format!("{}-{core}-{version}.state", game.rom.sha256))
    }
}

fn decode(bytes: &[u8], origin: Option<&Url>) -> Result<Manifest> {
    let mut manifest: Manifest =
        serde_json::from_slice(bytes).context("Read the catalogue JSON")?;
    ensure!(
        manifest.schema_version == 1,
        "Unsupported catalogue version"
    );
    ensure!(
        (1..=256).contains(&manifest.games.len()),
        "Invalid catalogue size"
    );
    manifest.games.retain(Game::playable);
    let mut ids = HashSet::new();
    for game in &mut manifest.games {
        ensure!(
            (1..=64).contains(&game.id.len())
                && game
                    .id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
                && ids.insert(game.id.clone()),
            "Invalid or duplicate game ID"
        );
        ensure!(
            [
                (&game.title, 90),
                (&game.author, 120),
                (&game.description, 240),
                (&game.license, 160)
            ]
            .into_iter()
            .all(|(text, max)| (1..=max).contains(&text.len())),
            "Invalid metadata for {}",
            game.id
        );
        ensure!(
            ((if game.game_boy() { 0x150 } else { 1 })..=ROM_BYTES).contains(&game.rom.size),
            "Invalid ROM size"
        );
        ensure!(
            game.rom.sha256.len() == 64
                && game
                    .rom
                    .sha256
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
            "Invalid ROM checksum"
        );
        let rom = if origin.is_some() {
            game.rom.local.as_deref().unwrap_or(&game.rom.url)
        } else {
            &game.rom.url
        };
        game.rom.url = resolve(rom, origin)?.to_string();
        game.source = resolve(&game.source, origin)?.to_string();
        if let Some(artwork) = &mut game.artwork
            && origin.is_some()
        {
            *artwork = resolve(artwork, origin)?.to_string();
        }
    }
    Ok(manifest)
}

fn resolve(value: &str, origin: Option<&Url>) -> Result<Url> {
    let url = match origin {
        Some(base) => base.join(value)?,
        None => Url::parse(value)?,
    };
    validate_url(url)
}

pub fn checked_url(value: &str) -> Result<Url> {
    validate_url(Url::parse(value)?)
}

fn validate_url(url: Url) -> Result<Url> {
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
    ensure!(
        (url.scheme() == "https" || (url.scheme() == "http" && loopback))
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none(),
        "Catalogue resources require HTTPS (loopback HTTP is available for development)"
    );
    Ok(url)
}

fn download(url: &Url, limit: usize) -> Result<Vec<u8>> {
    let config = ureq::Agent::config_builder()
        .https_only(url.scheme() == "https")
        .timeout_global(Some(Duration::from_secs(15)))
        .build();
    let mut response = ureq::Agent::new_with_config(config)
        .get(url.as_str())
        .call()?;
    read_bounded(response.body_mut().as_reader(), limit)
}

fn read_bounded(reader: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= limit,
        "File exceeds its maximum allowed size"
    );
    Ok(bytes)
}

fn read_optional(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    match fs::File::open(path) {
        Ok(file) => read_bounded(file, limit).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("Find a storage directory")?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_artwork_and_mirrored_roms_from_the_manifest_directory() -> Result<()> {
        let url = checked_url("https://example.com/retroport/v1/catalog.json")?;
        let manifest = decode(BUNDLED_CATALOGUE, Some(&url))?;
        assert_eq!(
            manifest
                .games
                .iter()
                .find(|game| game.id == "ucity")
                .unwrap()
                .artwork
                .as_deref(),
            Some("https://example.com/retroport/v1/artwork/ucity.png")
        );
        assert_eq!(
            manifest
                .games
                .iter()
                .find(|game| game.id == "solid-gold")
                .unwrap()
                .rom
                .url,
            "https://example.com/retroport/v1/roms/solid-gold.adf"
        );
        assert!(
            bundled_rom(
                manifest
                    .games
                    .iter()
                    .find(|game| game.id == "tobutobugirl")
                    .unwrap()
            )
            .is_some()
        );
        Ok(())
    }

    #[test]
    fn mixed_catalogue_keeps_playable_systems_and_skips_unknown_ones() -> Result<()> {
        let mut mixed: serde_json::Value = serde_json::from_slice(BUNDLED_CATALOGUE)?;
        let games = mixed["games"].as_array_mut().context("Catalogue games")?;
        let mut unknown = games[0].clone();
        unknown["id"] = "unknown-demo".into();
        unknown["platform"] = "Unrecognized platform".into();
        games.push(unknown);
        let expected = games.len() - 1;
        let manifest = decode(&serde_json::to_vec(&mixed)?, None)?;
        assert_eq!(manifest.games.len(), expected);
        let island = manifest
            .games
            .iter()
            .find(|game| game.id == "8-bit-island")
            .unwrap();
        assert!(island.playable());
        Ok(())
    }

    #[test]
    fn stores_saves_by_game_rom_and_core_version() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store {
            data: root.path().join("data"),
            cache: root.path().join("cache"),
        };
        let games = bundled_catalogue()?;
        let game = games.iter().find(|game| game.id == "tobutobugirl").unwrap();
        assert_eq!(store.rom(game)?, BUNDLED_ROM);
        let mut wrong_rom = BUNDLED_ROM.to_vec();
        wrong_rom[0] ^= 1;
        assert!(game.rom.verify(&wrong_rom).is_err());

        store.save_state(game, b"progress")?;
        assert_eq!(
            store.load_state(game)?.as_deref(),
            Some(b"progress".as_slice())
        );
        assert!(
            store
                .load_state(games.iter().find(|game| game.id == "ucity").unwrap())?
                .is_none()
        );
        let mut updated = game.clone();
        updated.rom.sha256 = "0".repeat(64);
        assert!(store.load_state(&updated)?.is_none());
        Ok(())
    }
}
