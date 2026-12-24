use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::models::{Settings, ThemeSettings};
use crate::services::paths;

// Binary settings format, version 4, little-endian:
//
//   0   4  magic "SYNS"
//   4   2  format version (u16, 4)
//   6   1  flags bitfield (see FLAG_*; bit 7 reserved, must be zero)
//   7   4  editor theme length (u32)
//  11   4  license key length (u32)
//  15   4  background media path length (u32, 0 = no background)
//  19   1  UI opacity (0-100)
//  20   3  accent colour (r, g, b)
//  23   3  text colour (r, g, b)
//  26   2  corner radius in pixels (u16)
//  28   n  editor theme, UTF-8
// 28+n  m  license key, UTF-8
// 28+n+m k  background media path, UTF-8
//
// Version 3 files (40-byte header, eight surface opacities) collapse those
// sliders into one UI opacity; version 2 files (32-byte header) use the old
// automatic fade when a background is set; version 1 files (15-byte header,
// theme then key) still decode.
//
// Fixed-width length prefixes keep every field independently skippable and
// make a truncated or oversized file detectable before anything is trusted.
const MAGIC: [u8; 4] = *b"SYNS";
const FORMAT_VERSION: u16 = 4;
const V1_HEADER_LEN: usize = 15;
const V2_HEADER_LEN: usize = 32;
const V3_HEADER_LEN: usize = 40;
const HEADER_LEN: usize = 28;
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_THEME_BYTES: u32 = 1024;
const MAX_KEY_BYTES: u32 = 64 * 1024;
const MAX_BACKGROUND_BYTES: u32 = 4096;
const MAX_LEGACY_BYTES: u64 = 64 * 1024;
const MAX_RADIUS: u16 = 64;

/// Background media cap: room for a short 1080p clip, small enough that every
/// window can hold its bytes in memory.
pub const MAX_MEDIA_BYTES: u64 = 16 * 1024 * 1024;
const MEDIA_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "mp4", "webm"];
/// A hostile media folder must not turn cleanup into an unbounded walk.
const MAX_MEDIA_CLEANUP_ENTRIES: usize = 1024;

const FLAG_CONSOLE: u8 = 1 << 0;
const FLAG_MCP: u8 = 1 << 1;
const FLAG_AUTO_INJECT: u8 = 1 << 2;
const FLAG_TOP_MOST: u8 = 1 << 3;
const FLAG_UNLOCK_FPS: u8 = 1 << 4;
const FLAG_TAB_CLOSING: u8 = 1 << 5;
const FLAG_CLEAR_EDITOR: u8 = 1 << 6;
const FLAG_RESERVED: u8 = 1 << 7;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum SettingsError {
    Io(io::Error),
    BadMagic,
    UnsupportedVersion(u16),
    ReservedFlags(u8),
    ThemeTooLong(u32),
    KeyTooLong(u32),
    BackgroundTooLong(u32),
    InvalidColor(&'static str),
    LengthMismatch { expected: usize, actual: usize },
    InvalidUtf8(&'static str),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::Io(error) => write!(formatter, "settings I/O error: {error}"),
            SettingsError::BadMagic => write!(formatter, "settings file has an unknown format"),
            SettingsError::UnsupportedVersion(version) => {
                write!(formatter, "settings file version {version} is not supported")
            }
            SettingsError::ReservedFlags(flags) => {
                write!(formatter, "settings flags 0x{flags:02x} use reserved bits")
            }
            SettingsError::ThemeTooLong(length) => {
                write!(formatter, "editor theme is {length} bytes, over the {MAX_THEME_BYTES} byte limit")
            }
            SettingsError::KeyTooLong(length) => {
                write!(formatter, "license key is {length} bytes, over the {MAX_KEY_BYTES} byte limit")
            }
            SettingsError::BackgroundTooLong(length) => {
                write!(
                    formatter,
                    "background path is {length} bytes, over the {MAX_BACKGROUND_BYTES} byte limit"
                )
            }
            SettingsError::InvalidColor(field) => {
                write!(formatter, "{field} is not a #rrggbb colour")
            }
            SettingsError::LengthMismatch { expected, actual } => {
                write!(formatter, "settings file declares {expected} bytes but holds {actual}")
            }
            SettingsError::InvalidUtf8(field) => write!(formatter, "settings {field} is not valid UTF-8"),
        }
    }
}

impl std::error::Error for SettingsError {}

impl From<io::Error> for SettingsError {
    fn from(error: io::Error) -> Self {
        SettingsError::Io(error)
    }
}

/// Why a background media file was refused. Every variant is a hard stop: the
/// theme falls back to no background rather than loading something unverified.
#[derive(Debug)]
pub enum MediaError {
    Io(io::Error),
    Missing(PathBuf),
    NotAFile(PathBuf),
    UnsupportedType(String),
    TooLarge(u64),
    UnsupportedScheme(String),
    RemoteNotSupported,
    OutsideMediaDir,
}

impl fmt::Display for MediaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MediaError::Io(error) => write!(formatter, "theme media I/O error: {error}"),
            MediaError::Missing(path) => write!(formatter, "{} does not exist", path.display()),
            MediaError::NotAFile(path) => write!(formatter, "{} is not a file", path.display()),
            MediaError::UnsupportedType(kind) => write!(
                formatter,
                "{kind} is not a supported background; use png, jpg, webp, mp4 or webm"
            ),
            MediaError::TooLarge(size) => write!(
                formatter,
                "background media is {size} bytes, over the {MAX_MEDIA_BYTES} byte limit"
            ),
            MediaError::UnsupportedScheme(scheme) => {
                write!(formatter, "the {scheme}: scheme is not allowed for background media")
            }
            MediaError::RemoteNotSupported => write!(
                formatter,
                "remote backgrounds are not supported; choose a local image or video"
            ),
            MediaError::OutsideMediaDir => {
                write!(formatter, "background media is outside the managed theme folder")
            }
        }
    }
}

impl std::error::Error for MediaError {}

impl From<io::Error> for MediaError {
    fn from(error: io::Error) -> Self {
        MediaError::Io(error)
    }
}

/// `%LOCALAPPDATA%\Synapse X\lib\settings.bin`, derived from the shared root
/// rather than the paths service so a legacy `settings.txt` remains readable.
fn storage_path() -> PathBuf {
    paths::root().join("lib").join("settings.bin")
}

fn backup_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".bak");
    PathBuf::from(name)
}

fn legacy_path() -> PathBuf {
    paths::root().join("lib").join("settings.txt")
}

/// `%LOCALAPPDATA%\Synapse X\theme\media`: the only folder a local background
/// may live in, so a hand-edited settings file cannot point the webview at an
/// arbitrary file on disk.
fn media_dir() -> PathBuf {
    paths::theme().join("media")
}

pub fn load() -> Settings {
    load_from(&storage_path(), &legacy_path())
}

pub fn save(settings: &Settings) -> Result<(), SettingsError> {
    paths::ensure_dirs();
    save_to(&storage_path(), &sanitize(settings))
}

/// Drops a background path that no longer validates, so a deleted or oversized
/// media file never blocks saving the rest of the settings.
fn sanitize(settings: &Settings) -> Settings {
    let mut next = settings.clone();
    if validate_media_path(&next.theme.background_path).is_err() {
        next.theme.background_path.clear();
    }
    next
}

/// Reset removes every copy so the next launch cannot migrate old values back.
pub fn reset() {
    for path in [storage_path(), backup_of(&storage_path()), legacy_path()] {
        let _ = fs::remove_file(path);
    }
    let _ = fs::remove_dir_all(media_dir());
}

fn flags(settings: &Settings) -> u8 {
    let mut flags = 0u8;
    if settings.console_enabled {
        flags |= FLAG_CONSOLE;
    }
    if settings.mcp_enabled {
        flags |= FLAG_MCP;
    }
    if settings.auto_inject {
        flags |= FLAG_AUTO_INJECT;
    }
    if settings.top_most {
        flags |= FLAG_TOP_MOST;
    }
    if settings.unlock_fps {
        flags |= FLAG_UNLOCK_FPS;
    }
    if settings.tab_closing_prompt {
        flags |= FLAG_TAB_CLOSING;
    }
    if settings.clear_editor_prompt {
        flags |= FLAG_CLEAR_EDITOR;
    }
    flags
}

fn check_flags(flags: u8) -> Result<(), SettingsError> {
    if flags & FLAG_RESERVED != 0 {
        return Err(SettingsError::ReservedFlags(flags));
    }
    Ok(())
}

fn parse_color(value: &str, field: &'static str) -> Result<[u8; 3], SettingsError> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() != 6 || !hex.chars().all(|character| character.is_ascii_hexdigit()) {
        return Err(SettingsError::InvalidColor(field));
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&hex[range], 16).map_err(|_| SettingsError::InvalidColor(field))
    };
    Ok([channel(0..2)?, channel(2..4)?, channel(4..6)?])
}

fn format_color([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// Sliders are clamped instead of rejected: a bad number is a cosmetic bug,
/// not a reason to lose every other setting.
fn clamp_percent(value: u8) -> u8 {
    value.min(100)
}

pub fn encode(settings: &Settings) -> Result<Vec<u8>, SettingsError> {
    let theme = settings.editor_theme.as_bytes();
    let key = settings.current_key.as_bytes();
    let background = settings.theme.background_path.as_bytes();
    if theme.len() > MAX_THEME_BYTES as usize {
        return Err(SettingsError::ThemeTooLong(theme.len() as u32));
    }
    if key.len() > MAX_KEY_BYTES as usize {
        return Err(SettingsError::KeyTooLong(key.len() as u32));
    }
    if background.len() > MAX_BACKGROUND_BYTES as usize {
        return Err(SettingsError::BackgroundTooLong(background.len() as u32));
    }
    let accent = parse_color(&settings.theme.accent_color, "accent colour")?;
    let text = parse_color(&settings.theme.text_color, "text colour")?;

    let mut bytes =
        Vec::with_capacity(HEADER_LEN + theme.len() + key.len() + background.len());
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    bytes.push(flags(settings));
    bytes.extend_from_slice(&(theme.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(key.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(background.len() as u32).to_le_bytes());
    bytes.push(clamp_percent(settings.theme.ui_opacity));
    bytes.extend_from_slice(&accent);
    bytes.extend_from_slice(&text);
    bytes.extend_from_slice(&settings.theme.corner_radius.min(MAX_RADIUS).to_le_bytes());
    bytes.extend_from_slice(theme);
    bytes.extend_from_slice(key);
    bytes.extend_from_slice(background);
    Ok(bytes)
}

pub fn decode(bytes: &[u8]) -> Result<Settings, SettingsError> {
    if bytes.len() < 4 {
        return Err(SettingsError::LengthMismatch { expected: 4, actual: bytes.len() });
    }
    if bytes[0..4] != MAGIC {
        return Err(SettingsError::BadMagic);
    }
    if bytes.len() < 6 {
        return Err(SettingsError::LengthMismatch { expected: 6, actual: bytes.len() });
    }
    match u16::from_le_bytes([bytes[4], bytes[5]]) {
        1 => decode_v1(bytes),
        2 => decode_v2(bytes),
        3 => decode_v3(bytes),
        4 => decode_v4(bytes),
        version => Err(SettingsError::UnsupportedVersion(version)),
    }
}

fn utf8(bytes: &[u8], field: &'static str) -> Result<String, SettingsError> {
    std::str::from_utf8(bytes)
        .map(str::to_string)
        .map_err(|_| SettingsError::InvalidUtf8(field))
}

/// Version 1 had no appearance fields; the theme takes its defaults.
fn decode_v1(bytes: &[u8]) -> Result<Settings, SettingsError> {
    if bytes.len() < V1_HEADER_LEN {
        return Err(SettingsError::LengthMismatch {
            expected: V1_HEADER_LEN,
            actual: bytes.len(),
        });
    }
    let flags = bytes[6];
    check_flags(flags)?;
    let theme_len = u32::from_le_bytes([bytes[7], bytes[8], bytes[9], bytes[10]]);
    let key_len = u32::from_le_bytes([bytes[11], bytes[12], bytes[13], bytes[14]]);
    if theme_len > MAX_THEME_BYTES {
        return Err(SettingsError::ThemeTooLong(theme_len));
    }
    if key_len > MAX_KEY_BYTES {
        return Err(SettingsError::KeyTooLong(key_len));
    }
    let expected = V1_HEADER_LEN
        .checked_add(theme_len as usize)
        .and_then(|total| total.checked_add(key_len as usize))
        .ok_or(SettingsError::LengthMismatch { expected: usize::MAX, actual: bytes.len() })?;
    if bytes.len() != expected {
        return Err(SettingsError::LengthMismatch { expected, actual: bytes.len() });
    }

    let theme_end = V1_HEADER_LEN + theme_len as usize;
    Ok(Settings {
        auto_inject: flags & FLAG_AUTO_INJECT != 0,
        tab_closing_prompt: flags & FLAG_TAB_CLOSING != 0,
        clear_editor_prompt: flags & FLAG_CLEAR_EDITOR != 0,
        top_most: flags & FLAG_TOP_MOST != 0,
        unlock_fps: flags & FLAG_UNLOCK_FPS != 0,
        editor_theme: utf8(&bytes[V1_HEADER_LEN..theme_end], "editor theme")?,
        current_key: utf8(&bytes[theme_end..], "license key")?,
        console_enabled: flags & FLAG_CONSOLE != 0,
        mcp_enabled: flags & FLAG_MCP != 0,
        theme: ThemeSettings::default(),
    })
}

fn legacy_surface_opacity(values: &[u8]) -> u8 {
    if values.is_empty() { return 100; }
    let total: u32 = values.iter().map(|&value| clamp_percent(value) as u32).sum();
    ((total + values.len() as u32 / 2) / values.len() as u32).min(100) as u8
}

/// Version 2 had no opacity sliders. With a background the old theme faded
/// the shell and panels; collapse that into the nearest single UI opacity.
fn legacy_v2_opacity(background_path: &str) -> u8 {
    if background_path.is_empty() { 100 }
    else { legacy_surface_opacity(&[40, 60, 60, 100, 100, 100, 100, 100]) }
}

fn decode_v2(bytes: &[u8]) -> Result<Settings, SettingsError> {
    if bytes.len() < V2_HEADER_LEN {
        return Err(SettingsError::LengthMismatch {
            expected: V2_HEADER_LEN,
            actual: bytes.len(),
        });
    }
    let flags = bytes[6];
    check_flags(flags)?;
    let theme_len = u32::from_le_bytes([bytes[7], bytes[8], bytes[9], bytes[10]]);
    let key_len = u32::from_le_bytes([bytes[11], bytes[12], bytes[13], bytes[14]]);
    let background_len = u32::from_le_bytes([bytes[15], bytes[16], bytes[17], bytes[18]]);
    if theme_len > MAX_THEME_BYTES {
        return Err(SettingsError::ThemeTooLong(theme_len));
    }
    if key_len > MAX_KEY_BYTES {
        return Err(SettingsError::KeyTooLong(key_len));
    }
    if background_len > MAX_BACKGROUND_BYTES {
        return Err(SettingsError::BackgroundTooLong(background_len));
    }
    let expected = V2_HEADER_LEN
        .checked_add(theme_len as usize)
        .and_then(|total| total.checked_add(key_len as usize))
        .and_then(|total| total.checked_add(background_len as usize))
        .ok_or(SettingsError::LengthMismatch { expected: usize::MAX, actual: bytes.len() })?;
    if bytes.len() != expected {
        return Err(SettingsError::LengthMismatch { expected, actual: bytes.len() });
    }
    let theme_end = V2_HEADER_LEN + theme_len as usize;
    let key_end = theme_end + key_len as usize;
    let background_path = utf8(&bytes[key_end..], "background path")?;
    let ui_opacity = legacy_v2_opacity(&background_path);
    Ok(Settings {
        auto_inject: flags & FLAG_AUTO_INJECT != 0,
        tab_closing_prompt: flags & FLAG_TAB_CLOSING != 0,
        clear_editor_prompt: flags & FLAG_CLEAR_EDITOR != 0,
        top_most: flags & FLAG_TOP_MOST != 0,
        unlock_fps: flags & FLAG_UNLOCK_FPS != 0,
        editor_theme: utf8(&bytes[V2_HEADER_LEN..theme_end], "editor theme")?,
        current_key: utf8(&bytes[theme_end..key_end], "license key")?,
        console_enabled: flags & FLAG_CONSOLE != 0,
        mcp_enabled: flags & FLAG_MCP != 0,
        theme: ThemeSettings {
            background_path,
            ui_opacity,
            accent_color: format_color([bytes[24], bytes[25], bytes[26]]),
            text_color: format_color([bytes[27], bytes[28], bytes[29]]),
            corner_radius: u16::from_le_bytes([bytes[30], bytes[31]]).min(MAX_RADIUS),
        },
    })
}

fn decode_v3(bytes: &[u8]) -> Result<Settings, SettingsError> {
    if bytes.len() < V3_HEADER_LEN {
        return Err(SettingsError::LengthMismatch {
            expected: V3_HEADER_LEN,
            actual: bytes.len(),
        });
    }
    let flags = bytes[6];
    check_flags(flags)?;
    let theme_len = u32::from_le_bytes([bytes[7], bytes[8], bytes[9], bytes[10]]);
    let key_len = u32::from_le_bytes([bytes[11], bytes[12], bytes[13], bytes[14]]);
    let background_len = u32::from_le_bytes([bytes[15], bytes[16], bytes[17], bytes[18]]);
    if theme_len > MAX_THEME_BYTES {
        return Err(SettingsError::ThemeTooLong(theme_len));
    }
    if key_len > MAX_KEY_BYTES {
        return Err(SettingsError::KeyTooLong(key_len));
    }
    if background_len > MAX_BACKGROUND_BYTES {
        return Err(SettingsError::BackgroundTooLong(background_len));
    }
    let expected = V3_HEADER_LEN
        .checked_add(theme_len as usize)
        .and_then(|total| total.checked_add(key_len as usize))
        .and_then(|total| total.checked_add(background_len as usize))
        .ok_or(SettingsError::LengthMismatch { expected: usize::MAX, actual: bytes.len() })?;
    if bytes.len() != expected {
        return Err(SettingsError::LengthMismatch { expected, actual: bytes.len() });
    }
    let theme_end = V3_HEADER_LEN + theme_len as usize;
    let key_end = theme_end + key_len as usize;
    Ok(Settings {
        auto_inject: flags & FLAG_AUTO_INJECT != 0,
        tab_closing_prompt: flags & FLAG_TAB_CLOSING != 0,
        clear_editor_prompt: flags & FLAG_CLEAR_EDITOR != 0,
        top_most: flags & FLAG_TOP_MOST != 0,
        unlock_fps: flags & FLAG_UNLOCK_FPS != 0,
        editor_theme: utf8(&bytes[V3_HEADER_LEN..theme_end], "editor theme")?,
        current_key: utf8(&bytes[theme_end..key_end], "license key")?,
        console_enabled: flags & FLAG_CONSOLE != 0,
        mcp_enabled: flags & FLAG_MCP != 0,
        theme: ThemeSettings {
            background_path: utf8(&bytes[key_end..], "background path")?,
            ui_opacity: legacy_surface_opacity(&bytes[32..40]),
            accent_color: format_color([bytes[24], bytes[25], bytes[26]]),
            text_color: format_color([bytes[27], bytes[28], bytes[29]]),
            corner_radius: u16::from_le_bytes([bytes[30], bytes[31]]).min(MAX_RADIUS),
        },
    })
}

fn decode_v4(bytes: &[u8]) -> Result<Settings, SettingsError> {
    if bytes.len() < HEADER_LEN {
        return Err(SettingsError::LengthMismatch {
            expected: HEADER_LEN,
            actual: bytes.len(),
        });
    }
    let flags = bytes[6];
    check_flags(flags)?;
    let theme_len = u32::from_le_bytes([bytes[7], bytes[8], bytes[9], bytes[10]]);
    let key_len = u32::from_le_bytes([bytes[11], bytes[12], bytes[13], bytes[14]]);
    let background_len = u32::from_le_bytes([bytes[15], bytes[16], bytes[17], bytes[18]]);
    if theme_len > MAX_THEME_BYTES {
        return Err(SettingsError::ThemeTooLong(theme_len));
    }
    if key_len > MAX_KEY_BYTES {
        return Err(SettingsError::KeyTooLong(key_len));
    }
    if background_len > MAX_BACKGROUND_BYTES {
        return Err(SettingsError::BackgroundTooLong(background_len));
    }
    let expected = HEADER_LEN
        .checked_add(theme_len as usize)
        .and_then(|total| total.checked_add(key_len as usize))
        .and_then(|total| total.checked_add(background_len as usize))
        .ok_or(SettingsError::LengthMismatch { expected: usize::MAX, actual: bytes.len() })?;
    if bytes.len() != expected {
        return Err(SettingsError::LengthMismatch { expected, actual: bytes.len() });
    }
    let theme_end = HEADER_LEN + theme_len as usize;
    let key_end = theme_end + key_len as usize;
    Ok(Settings {
        auto_inject: flags & FLAG_AUTO_INJECT != 0,
        tab_closing_prompt: flags & FLAG_TAB_CLOSING != 0,
        clear_editor_prompt: flags & FLAG_CLEAR_EDITOR != 0,
        top_most: flags & FLAG_TOP_MOST != 0,
        unlock_fps: flags & FLAG_UNLOCK_FPS != 0,
        editor_theme: utf8(&bytes[HEADER_LEN..theme_end], "editor theme")?,
        current_key: utf8(&bytes[theme_end..key_end], "license key")?,
        console_enabled: flags & FLAG_CONSOLE != 0,
        mcp_enabled: flags & FLAG_MCP != 0,
        theme: ThemeSettings {
            background_path: utf8(&bytes[key_end..], "background path")?,
            ui_opacity: clamp_percent(bytes[19]),
            accent_color: format_color([bytes[20], bytes[21], bytes[22]]),
            text_color: format_color([bytes[23], bytes[24], bytes[25]]),
            corner_radius: u16::from_le_bytes([bytes[26], bytes[27]]).min(MAX_RADIUS),
        },
    })
}

/// Reads at most `max` bytes so a hostile or corrupt file cannot balloon.
fn read_limited(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file exceeds the size limit"));
    }
    Ok(bytes)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "settings path has no parent"))?;
    fs::create_dir_all(parent)?;
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".settings.bin.{}.{}.tmp", std::process::id(), sequence));
    let result = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        // Windows cannot rename over an open handle.
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub fn save_to(path: &Path, settings: &Settings) -> Result<(), SettingsError> {
    let bytes = encode(settings)?;
    write_atomic(path, &bytes)?;
    Ok(())
}

/// The scheme of an absolute URL, or `None` for a plain path. A single letter
/// followed by a slash or backslash is a Windows drive, not a scheme.
fn scheme_of(value: &str) -> Option<String> {
    let (scheme, rest) = value.split_once(':')?;
    let mut characters = scheme.chars();
    if !characters.next()?.is_ascii_alphabetic() {
        return None;
    }
    if !characters.all(|character| {
        character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
    }) {
        return None;
    }
    if scheme.len() == 1 && (rest.starts_with('\\') || rest.starts_with('/')) {
        return None;
    }
    Some(scheme.to_ascii_lowercase())
}

fn media_extension(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(extension)
}

/// Existence, file-ness, extension allowlist and size cap for one media file.
fn check_media_file(path: &Path, max: u64) -> Result<String, MediaError> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(MediaError::Missing(path.to_path_buf()));
        }
        Err(error) => return Err(MediaError::Io(error)),
    };
    if !metadata.is_file() {
        return Err(MediaError::NotAFile(path.to_path_buf()));
    }
    let extension =
        media_extension(path).ok_or_else(|| MediaError::UnsupportedType("a file without an extension".to_string()))?;
    if !MEDIA_EXTENSIONS.contains(&extension.as_str()) {
        return Err(MediaError::UnsupportedType(format!("the .{extension} extension")));
    }
    if metadata.len() > max {
        return Err(MediaError::TooLarge(metadata.len()));
    }
    Ok(extension)
}

fn ensure_inside(path: &Path, folder: &Path) -> Result<(), MediaError> {
    let file = fs::canonicalize(path)?;
    let root = fs::canonicalize(folder)?;
    if !file.starts_with(&root) {
        return Err(MediaError::OutsideMediaDir);
    }
    Ok(())
}

/// Validates a path stored in settings. Remote media is only ever allowed over
/// https; local media must exist, fit the cap and live in the managed folder.
pub fn validate_media_path(value: &str) -> Result<(), MediaError> {
    if value.is_empty() {
        return Ok(());
    }
    if let Some(scheme) = scheme_of(value) {
        return if scheme == "https" {
            Ok(())
        } else {
            Err(MediaError::UnsupportedScheme(scheme))
        };
    }
    let path = Path::new(value);
    check_media_file(path, MAX_MEDIA_BYTES)?;
    ensure_inside(path, &media_dir())
}

/// Reads the bytes of a copied background for the webview. Remote paths are
/// refused here; they have nothing local to read.
pub fn read_media(value: &str) -> Result<Vec<u8>, MediaError> {
    if let Some(scheme) = scheme_of(value) {
        return if scheme == "https" {
            Err(MediaError::RemoteNotSupported)
        } else {
            Err(MediaError::UnsupportedScheme(scheme))
        };
    }
    read_media_from(Path::new(value), &media_dir())
}

fn read_media_from(path: &Path, folder: &Path) -> Result<Vec<u8>, MediaError> {
    check_media_file(path, MAX_MEDIA_BYTES)?;
    ensure_inside(path, folder)?;
    read_limited(path, MAX_MEDIA_BYTES).map_err(MediaError::Io)
}

/// Copies a local image or video into the managed media folder under a
/// content-hash name, so the theme survives the original being moved. Older
/// copies are removed afterwards; a crash between copy and settings save
/// leaves at most one stale file, never a broken saved path (the next save
/// revalidates and clears it).
pub fn import_media(source: &Path) -> Result<String, MediaError> {
    import_media_into(source, &media_dir())
}

fn import_media_into(source: &Path, folder: &Path) -> Result<String, MediaError> {
    let text = source.to_string_lossy();
    if let Some(scheme) = scheme_of(&text) {
        return if scheme == "https" {
            Err(MediaError::RemoteNotSupported)
        } else {
            Err(MediaError::UnsupportedScheme(scheme))
        };
    }
    let extension = check_media_file(source, MAX_MEDIA_BYTES)?;
    let bytes = read_limited(source, MAX_MEDIA_BYTES)?;
    fs::create_dir_all(folder)?;
    let destination = folder.join(format!("{:016x}.{extension}", content_hash(&bytes)));
    if !destination.exists() {
        write_atomic(&destination, &bytes)?;
    }
    cleanup_media(folder, &destination);
    Ok(destination.to_string_lossy().into_owned())
}

/// FNV-1a over the file contents. It names the copy; it is a dedup hash, not a
/// security digest.
fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn cleanup_media(folder: &Path, keep: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten().take(MAX_MEDIA_CLEANUP_ENTRIES) {
        let path = entry.path();
        if path == keep {
            continue;
        }
        if entry.file_type().map(|kind| kind.is_file()).unwrap_or(false) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Keeps the unreadable file for inspection, then fails closed to defaults.
fn quarantine(path: &Path) {
    let _ = fs::copy(path, backup_of(path));
}

pub fn load_from(path: &Path, legacy: &Path) -> Settings {
    match read_limited(path, MAX_FILE_BYTES) {
        Ok(bytes) => match decode(&bytes) {
            Ok(settings) => settings,
            Err(_) => {
                quarantine(path);
                Settings::default()
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => migrate_legacy(legacy, path),
        Err(_) => {
            quarantine(path);
            Settings::default()
        }
    }
}

/// The pre-binary file was nine CRLF lines in GlobalVariablesClass order.
fn migrate_legacy(legacy: &Path, target: &Path) -> Settings {
    let Ok(bytes) = read_limited(legacy, MAX_LEGACY_BYTES) else {
        return Settings::default();
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Settings::default();
    };
    let settings = parse_legacy(&text);
    // Best effort: if the write fails the text file is simply parsed again.
    let _ = save_to(target, &settings);
    settings
}

/// bool.TryParse: trims whitespace, accepts True/False in any casing, and
/// yields false when the text is not a boolean.
fn try_parse_bool(value: Option<&str>) -> bool {
    value
        .map(str::trim)
        .map(|text| text.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// The console/MCP lines default to true when missing or unparsable.
fn parse_bool_or(value: Option<&str>, fallback: bool) -> bool {
    match value.map(str::trim) {
        Some(text) if text.eq_ignore_ascii_case("true") => true,
        Some(text) if text.eq_ignore_ascii_case("false") => false,
        _ => fallback,
    }
}

fn parse_legacy(text: &str) -> Settings {
    let mut lines = text.lines();
    // The exact read order of GlobalVariablesClass.LoadSettingsAsync.
    let auto_inject = try_parse_bool(lines.next());
    let tab_closing_prompt = try_parse_bool(lines.next());
    let clear_editor_prompt = try_parse_bool(lines.next());
    let top_most = try_parse_bool(lines.next());
    let unlock_fps = try_parse_bool(lines.next());
    let editor_theme = lines.next().unwrap_or("").to_string();
    let current_key = lines.next().unwrap_or("").to_string();
    let console_enabled = parse_bool_or(lines.next(), true);
    let mcp_enabled = parse_bool_or(lines.next(), true);

    Settings {
        auto_inject,
        tab_closing_prompt,
        clear_editor_prompt,
        top_most,
        unlock_fps,
        editor_theme,
        current_key,
        console_enabled,
        mcp_enabled,
        theme: ThemeSettings::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "synapse-settings-{label}-{}-{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample() -> Settings {
        Settings {
            auto_inject: true,
            tab_closing_prompt: false,
            clear_editor_prompt: true,
            top_most: false,
            unlock_fps: true,
            editor_theme: "monokai".to_string(),
            current_key: "SYN-KEY-42".to_string(),
            console_enabled: false,
            mcp_enabled: true,
            theme: ThemeSettings {
                background_path: "C:\\Users\\user\\AppData\\Local\\Synapse X\\theme\\media\\0123456789abcdef.mp4"
                    .to_string(),
                ui_opacity: 68,
                accent_color: "#ff8800".to_string(),
                text_color: "#e0e0e0".to_string(),
                corner_radius: 6,
            },
        }
    }

    fn assert_same(actual: &Settings, expected: &Settings) {
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }

    #[test]
    fn roundtrip_preserves_every_field() {
        let dir = TempDir::new("roundtrip");
        let bin = dir.file("settings.bin");
        save_to(&bin, &sample()).unwrap();
        assert!(fs::read(&bin).unwrap().starts_with(&MAGIC));
        assert_same(&load_from(&bin, &dir.file("settings.txt")), &sample());
    }

    fn encode_v1(theme: &str, key: &str, flags: u8) -> Vec<u8> {
        let mut bytes = Vec::from(MAGIC);
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.push(flags);
        bytes.extend_from_slice(&(theme.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(key.len() as u32).to_le_bytes());
        bytes.extend_from_slice(theme.as_bytes());
        bytes.extend_from_slice(key.as_bytes());
        bytes
    }

    #[test]
    fn version_4_header_layout_is_stable() {
        let bytes = encode(&Settings::default()).unwrap();
        assert_eq!(&bytes[0..4], &MAGIC);
        assert_eq!(&bytes[4..6], &FORMAT_VERSION.to_le_bytes());
        // console, MCP, top most, tab prompt and clear prompt are on by default.
        assert_eq!(bytes[6], 0b0110_1011);
        assert_eq!(&bytes[7..11], &23u32.to_le_bytes());
        assert_eq!(&bytes[11..15], &0u32.to_le_bytes());
        assert_eq!(&bytes[15..19], &0u32.to_le_bytes());
        assert_eq!(bytes[19], 100);
        assert_eq!(&bytes[20..23], &[0x2c, 0x3e, 0x4e]);
        assert_eq!(&bytes[23..26], &[255, 255, 255]);
        assert_eq!(&bytes[26..28], &0u16.to_le_bytes());
        assert_eq!(bytes.len(), HEADER_LEN + "tomorrow_night_eighties".len());
    }

    fn encode_v2(background: &str) -> Vec<u8> {
        let mut bytes = Vec::from(MAGIC);
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&(background.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&[100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        bytes.extend_from_slice(background.as_bytes());
        bytes
    }

    #[test]
    fn version_2_files_collapse_the_old_automatic_surface_fade() {
        let plain = decode(&encode_v2("")).unwrap();
        assert_eq!(plain.theme.ui_opacity, 100);
        let media = decode(&encode_v2("C:\\bg.png")).unwrap();
        assert_eq!(media.theme.ui_opacity, 83);
    }

    #[test]
    fn version_3_files_collapse_surface_opacities() {
        let mut bytes = Vec::from(MAGIC);
        bytes.extend_from_slice(&3u16.to_le_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 13]);
        bytes.extend_from_slice(&[70, 75, 80, 85, 90, 95, 65, 60]);
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.theme.ui_opacity, 78);
    }

    #[test]
    fn version_1_files_still_load_with_default_theme() {
        let bytes = encode_v1("monokai", "OLD-KEY", FLAG_TOP_MOST | FLAG_TAB_CLOSING);
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.editor_theme, "monokai");
        assert_eq!(decoded.current_key, "OLD-KEY");
        assert!(decoded.top_most);
        assert!(decoded.tab_closing_prompt);
        assert!(!decoded.auto_inject);
        assert_eq!(decoded.theme, ThemeSettings::default());
    }

    #[test]
    fn version_1_settings_migrate_to_version_2_on_save() {
        let dir = TempDir::new("v1-migration");
        let bin = dir.file("settings.bin");
        fs::write(&bin, encode_v1("monokai", "KEY", FLAG_TOP_MOST)).unwrap();

        let loaded = load_from(&bin, &dir.file("settings.txt"));
        assert_eq!(loaded.editor_theme, "monokai");
        assert_eq!(loaded.current_key, "KEY");
        assert_eq!(loaded.theme, ThemeSettings::default());

        save_to(&bin, &loaded).unwrap();
        let bytes = fs::read(&bin).unwrap();
        assert_eq!(&bytes[4..6], &FORMAT_VERSION.to_le_bytes());
        assert_same(&load_from(&bin, &dir.file("settings.txt")), &loaded);
    }

    #[test]
    fn corrupt_magic_falls_back_and_keeps_backup() {
        let dir = TempDir::new("corrupt");
        let bin = dir.file("settings.bin");
        let garbage = b"NOPE\x01\x00garbage".to_vec();
        fs::write(&bin, &garbage).unwrap();

        assert_same(&load_from(&bin, &dir.file("settings.txt")), &Settings::default());
        assert_eq!(fs::read(backup_of(&bin)).unwrap(), garbage);
        // The original stays put: the next launch fails closed the same way.
        assert_eq!(fs::read(&bin).unwrap(), garbage);
    }

    #[test]
    fn wrong_version_and_reserved_flags_fall_back() {
        let dir = TempDir::new("version");
        let bin = dir.file("settings.bin");
        let legacy = dir.file("settings.txt");

        let mut future = encode(&sample()).unwrap();
        future[4..6].copy_from_slice(&5u16.to_le_bytes());
        fs::write(&bin, &future).unwrap();
        assert_same(&load_from(&bin, &legacy), &Settings::default());

        let mut reserved = encode(&sample()).unwrap();
        reserved[6] |= FLAG_RESERVED;
        fs::write(&bin, &reserved).unwrap();
        assert_same(&load_from(&bin, &legacy), &Settings::default());
    }

    #[test]
    fn truncation_and_trailing_bytes_fall_back() {
        let dir = TempDir::new("truncated");
        let bin = dir.file("settings.bin");
        let legacy = dir.file("settings.txt");
        let bytes = encode(&sample()).unwrap();

        for bad in [&bytes[..5], &bytes[..bytes.len() - 1]] {
            fs::write(&bin, bad).unwrap();
            assert_same(&load_from(&bin, &legacy), &Settings::default());
        }

        let mut trailing = bytes.clone();
        trailing.push(0);
        fs::write(&bin, &trailing).unwrap();
        assert_same(&load_from(&bin, &legacy), &Settings::default());
    }

    #[test]
    fn invalid_utf8_falls_back() {
        let dir = TempDir::new("utf8");
        let bin = dir.file("settings.bin");
        let mut bytes = encode(&sample()).unwrap();
        bytes[HEADER_LEN] = 0xFF;
        fs::write(&bin, &bytes).unwrap();
        assert_same(&load_from(&bin, &dir.file("settings.txt")), &Settings::default());
    }

    #[test]
    fn oversize_files_are_rejected() {
        let dir = TempDir::new("oversize");
        let bin = dir.file("settings.bin");
        let legacy = dir.file("settings.txt");

        fs::write(&bin, vec![0u8; MAX_FILE_BYTES as usize + 1]).unwrap();
        assert_same(&load_from(&bin, &legacy), &Settings::default());

        let header = |theme_len: u32, key_len: u32, background_len: u32| {
            let mut bytes = Vec::from(MAGIC);
            bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
            bytes.push(0);
            bytes.extend_from_slice(&theme_len.to_le_bytes());
            bytes.extend_from_slice(&key_len.to_le_bytes());
            bytes.extend_from_slice(&background_len.to_le_bytes());
            // UI opacity, two colours and radius.
            bytes.extend_from_slice(&[0u8; 9]);
            bytes
        };

        fs::write(&bin, header(0, MAX_KEY_BYTES + 1, 0)).unwrap();
        assert_same(&load_from(&bin, &legacy), &Settings::default());

        fs::write(&bin, header(MAX_THEME_BYTES + 1, 0, 0)).unwrap();
        assert_same(&load_from(&bin, &legacy), &Settings::default());

        fs::write(&bin, header(0, 0, MAX_BACKGROUND_BYTES + 1)).unwrap();
        assert_same(&load_from(&bin, &legacy), &Settings::default());
    }

    #[test]
    fn oversized_fields_are_not_written() {
        let dir = TempDir::new("oversized-write");
        let mut settings = sample();
        settings.editor_theme = "x".repeat(MAX_THEME_BYTES as usize + 1);
        assert!(matches!(
            save_to(&dir.file("settings.bin"), &settings),
            Err(SettingsError::ThemeTooLong(_))
        ));

        settings = sample();
        settings.current_key = "k".repeat(MAX_KEY_BYTES as usize + 1);
        assert!(matches!(
            save_to(&dir.file("settings.bin"), &settings),
            Err(SettingsError::KeyTooLong(_))
        ));

        settings = sample();
        settings.theme.background_path = "b".repeat(MAX_BACKGROUND_BYTES as usize + 1);
        assert!(matches!(
            save_to(&dir.file("settings.bin"), &settings),
            Err(SettingsError::BackgroundTooLong(_))
        ));

        settings = sample();
        settings.theme.accent_color = "blue".to_string();
        assert!(matches!(
            save_to(&dir.file("settings.bin"), &settings),
            Err(SettingsError::InvalidColor("accent colour"))
        ));
        assert!(!dir.file("settings.bin").exists());
    }

    #[test]
    fn legacy_settings_txt_migrates_once() {
        let dir = TempDir::new("legacy");
        let bin = dir.file("settings.bin");
        let legacy = dir.file("settings.txt");
        fs::write(
            &legacy,
            "True\r\nFalse\r\nTrue\r\nTrue\r\nFalse\r\nmonokai\r\nLEGACY-KEY\r\nFalse\r\nTrue\r\n",
        )
        .unwrap();

        let expected = Settings {
            auto_inject: true,
            tab_closing_prompt: false,
            clear_editor_prompt: true,
            top_most: true,
            unlock_fps: false,
            editor_theme: "monokai".to_string(),
            current_key: "LEGACY-KEY".to_string(),
            console_enabled: false,
            mcp_enabled: true,
            theme: ThemeSettings::default(),
        };
        assert_same(&load_from(&bin, &legacy), &expected);
        assert!(bin.exists());

        // Once the binary file exists the text file is ignored.
        fs::write(
            &legacy,
            "False\r\nFalse\r\nFalse\r\nFalse\r\nFalse\r\nother\r\nOTHER-KEY\r\nTrue\r\nTrue\r\n",
        )
        .unwrap();
        assert_same(&load_from(&bin, &legacy), &expected);
    }

    #[test]
    fn legacy_defaults_fill_missing_tail_lines() {
        let dir = TempDir::new("legacy-short");
        let bin = dir.file("settings.bin");
        let legacy = dir.file("settings.txt");
        fs::write(&legacy, "True\r\n").unwrap();

        let loaded = load_from(&bin, &legacy);
        assert!(loaded.auto_inject);
        assert!(loaded.console_enabled);
        assert!(loaded.mcp_enabled);
        assert_eq!(loaded.editor_theme, "");
    }

    #[test]
    fn media_files_are_validated() {
        let dir = TempDir::new("media-validate");
        let image = dir.file("bg.png");
        fs::write(&image, b"png").unwrap();
        assert_eq!(check_media_file(&image, 16).unwrap(), "png");

        assert!(matches!(
            check_media_file(&dir.file("nope.png"), 16),
            Err(MediaError::Missing(_))
        ));

        let gif = dir.file("bg.gif");
        fs::write(&gif, b"gif").unwrap();
        assert!(matches!(
            check_media_file(&gif, 16),
            Err(MediaError::UnsupportedType(_))
        ));

        let big = dir.file("big.mp4");
        fs::write(&big, vec![0u8; 17]).unwrap();
        assert!(matches!(check_media_file(&big, 16), Err(MediaError::TooLarge(17))));

        assert!(matches!(check_media_file(&dir.0, 16), Err(MediaError::NotAFile(_))));
    }

    #[test]
    fn media_schemes_are_allowlisted() {
        assert_eq!(scheme_of("C:\\Windows\\win.ini"), None);
        assert_eq!(scheme_of("d:/media/bg.png"), None);
        assert_eq!(scheme_of("https://example.com/bg.png").as_deref(), Some("https"));
        assert_eq!(scheme_of("http://example.com/bg.png").as_deref(), Some("http"));
        assert_eq!(scheme_of("javascript:alert(1)").as_deref(), Some("javascript"));

        assert!(validate_media_path("").is_ok());
        assert!(validate_media_path("https://example.com/bg.png").is_ok());
        assert!(matches!(
            validate_media_path("http://example.com/bg.png"),
            Err(MediaError::UnsupportedScheme(scheme)) if scheme == "http"
        ));
        assert!(matches!(
            validate_media_path("javascript:alert(1)"),
            Err(MediaError::UnsupportedScheme(_))
        ));
        assert!(matches!(
            validate_media_path("file:///C:/Windows/win.ini"),
            Err(MediaError::UnsupportedScheme(_))
        ));
    }

    #[test]
    fn import_copies_hashed_media_and_cleans_old_copies() {
        let dir = TempDir::new("media-import");
        let folder = dir.file("store");
        let first = dir.file("first.png");
        fs::write(&first, b"first-image").unwrap();

        let stored = import_media_into(&first, &folder).unwrap();
        let stored_path = PathBuf::from(&stored);
        assert!(stored_path.starts_with(&folder));
        assert!(stored_path.file_name().unwrap().to_str().unwrap().ends_with(".png"));
        assert_eq!(fs::read(&stored_path).unwrap(), b"first-image");

        // The same content dedups to the same name.
        assert_eq!(import_media_into(&first, &folder).unwrap(), stored);

        let second = dir.file("second.webm");
        fs::write(&second, b"second-video").unwrap();
        let next = import_media_into(&second, &folder).unwrap();
        assert!(!stored_path.exists());
        assert!(PathBuf::from(next).exists());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    }

    #[test]
    fn media_reads_are_confined_to_the_media_folder() {
        let dir = TempDir::new("media-read");
        let folder = dir.file("store");
        fs::create_dir_all(&folder).unwrap();
        let inside = folder.join("bg.png");
        fs::write(&inside, b"inside").unwrap();
        assert_eq!(read_media_from(&inside, &folder).unwrap(), b"inside");

        let outside = dir.file("secret.png");
        fs::write(&outside, b"secret").unwrap();
        assert!(matches!(
            read_media_from(&outside, &folder),
            Err(MediaError::OutsideMediaDir)
        ));

        assert!(matches!(
            read_media("https://example.com/bg.png"),
            Err(MediaError::RemoteNotSupported)
        ));
    }

    #[test]
    fn save_drops_a_background_that_no_longer_validates() {
        // sample() points at a media file that does not exist on this machine.
        assert!(sanitize(&sample()).theme.background_path.is_empty());

        let mut remote = sample();
        remote.theme.background_path = "https://example.com/bg.png".to_string();
        assert_eq!(
            sanitize(&remote).theme.background_path,
            "https://example.com/bg.png"
        );
    }
}
