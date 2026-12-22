#![cfg(windows)]

use std::io;
use std::path::Path;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use tokio::time::timeout;

pub const MAX_REPLY_BYTES: u32 = 1024 * 1024;
pub const PREFERRED_TAG: &str = "cpp";

pub struct Pipe {
    inner: NamedPipeClient,
}

/// A strict UTF-8 decoder, matching new UTF8Encoding(false, true) in C#.
fn decode_utf8(bytes: &[u8]) -> io::Result<String> {
    String::from_utf8(bytes.to_vec())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the executor reply is not valid UTF-8"))
}

pub fn has_payload_hash(tag: &str) -> bool {
    tag.len() == 20
        && tag.starts_with("cpp_")
        && tag[4..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Mirrors ExecutorBackendService.PipeTagsForPid.
pub fn pipe_tags_for_pid(endpoints: &[String], pid: u32, preferred: &str) -> Vec<String> {
    const PREFIX: &str = "elixir_lua_";
    let suffix = format!("_{pid}");
    let mut tags: Vec<String> = endpoints
        .iter()
        .filter_map(|endpoint| Path::new(endpoint).file_name().map(|name| name.to_string_lossy().into_owned()))
        .filter(|name| name.starts_with(PREFIX) && name.ends_with(&suffix) && name.len() > PREFIX.len() + suffix.len())
        .map(|name| name[PREFIX.len()..name.len() - suffix.len()].to_string())
        .filter(|tag| tag == preferred || tag == "cpp" || has_payload_hash(tag))
        .collect();
    tags.sort();
    tags.dedup();
    tags.sort_by_key(|tag| if tag == preferred { 0 } else { 1 });
    tags.truncate(16);
    tags
}

pub fn list_pipe_endpoints() -> io::Result<Vec<String>> {
    let mut endpoints = Vec::new();
    for entry in std::fs::read_dir(r"\\.\pipe\")? {
        let entry = entry?;
        endpoints.push(entry.path().to_string_lossy().into_owned());
    }
    Ok(endpoints)
}

impl Pipe {
    pub async fn open(pid: u32, tag: &str, millis: u64) -> io::Result<Self> {
        let name = format!(r"\\.\pipe\elixir_lua_{tag}_{pid}");
        let opened = timeout(Duration::from_millis(millis.max(1)), async {
            ClientOptions::new().open(name.as_str())
        })
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pipe connect timed out"))??;
        Ok(Self { inner: opened })
    }

    pub async fn write_all(&mut self, data: &[u8], millis: u64) -> io::Result<()> {
        timeout(Duration::from_millis(millis.max(1)), async {
            self.inner.write_all(data).await?;
            self.inner.flush().await
        })
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pipe write timed out"))?
    }

    pub async fn read_exactly(&mut self, buf: &mut [u8], millis: u64) -> io::Result<()> {
        timeout(Duration::from_millis(millis.max(1)), async {
            let mut read = 0usize;
            while read < buf.len() {
                let count = self.inner.read(&mut buf[read..]).await?;
                if count == 0 {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the executor pipe closed early"));
                }
                read += count;
            }
            Ok(())
        })
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pipe read timed out"))?
    }

    pub async fn read_blob(&mut self, millis: u64) -> io::Result<String> {
        let mut size = [0u8; 4];
        self.read_exactly(&mut size, millis).await?;
        let size = u32::from_le_bytes(size);
        if size > MAX_REPLY_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the executor reply exceeds 1 MiB"));
        }
        let mut bytes = vec![0u8; size as usize];
        self.read_exactly(&mut bytes, millis).await?;
        decode_utf8(&bytes)
    }

    /// One request and its reply share the caller's deadline. `millis` is the
    /// per-operation budget, matching the CancellationTokenSource in C#.
    pub async fn command_byte(&mut self, command: u8, millis: u64) -> io::Result<u8> {
        self.write_all(&[command], millis).await?;
        let mut reply = [0u8; 1];
        self.read_exactly(&mut reply, millis).await?;
        Ok(reply[0])
    }

    pub async fn blob_command(&mut self, command: u8, millis: u64) -> io::Result<String> {
        self.write_all(&[command], millis).await?;
        self.read_blob(millis).await
    }
}
