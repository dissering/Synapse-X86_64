//! Pure-Rust zstd framing.
//!
//! Compression emits specification-compliant zstd frames made of raw and RLE
//! blocks, so the `zstdcompress` API keeps working without a C dependency. The
//! trade-off is that the output is not entropy-compressed: it is the input
//! size plus a small frame/block overhead. Decompression uses the pure-Rust
//! `ruzstd` decoder and is bounded by the caller.

const ZSTD_MAGIC: u32 = 0xFD2F_B528;
const MAX_BLOCK: usize = 128 * 1024;

/// Encode `data` as a valid zstd frame using raw/RLE blocks.
pub(crate) fn compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 32 + data.len() / MAX_BLOCK * 3);
    out.extend_from_slice(&ZSTD_MAGIC.to_le_bytes());
    // Frame header descriptor: single segment, 8-byte content size, no
    // checksum, no dictionary.
    out.push(0xE0);
    out.extend_from_slice(&(data.len() as u64).to_le_bytes());

    if data.is_empty() {
        // One last, empty raw block.
        out.extend_from_slice(&[1, 0, 0]);
        return out;
    }

    let chunks: Vec<&[u8]> = data.chunks(MAX_BLOCK).collect();
    for (i, chunk) in chunks.iter().enumerate() {
        let last = i + 1 == chunks.len();
        let header = |block_type: u32, size: u32| -> [u8; 3] {
            let word = (last as u32) | (block_type << 1) | (size << 3);
            let bytes = word.to_le_bytes();
            [bytes[0], bytes[1], bytes[2]]
        };
        if chunk.len() > 1 && chunk.iter().all(|&b| b == chunk[0]) {
            // RLE block: the size is the decompressed size, one byte follows.
            out.extend_from_slice(&header(1, chunk.len() as u32));
            out.push(chunk[0]);
        } else {
            out.extend_from_slice(&header(0, chunk.len() as u32));
            out.extend_from_slice(chunk);
        }
    }
    out
}

/// Decode a zstd stream, refusing output beyond `max_output` bytes.
pub(crate) fn decompress_bounded(input: &[u8], max_output: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(input)
        .map_err(|_| "invalid zstd data".to_string())?;
    let mut output = Vec::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = decoder
            .read(&mut buffer)
            .map_err(|_| "invalid zstd data".to_string())?;
        if read == 0 {
            break;
        }
        if output.len().saturating_add(read) > max_output {
            return Err("zstd payload too large".to_string());
        }
        output.extend_from_slice(&buffer[..read]);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_frames_roundtrip() {
        for size in [0usize, 1, 100, MAX_BLOCK, MAX_BLOCK + 1, 300_000] {
            let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
            let encoded = compress(&data);
            let decoded = decompress_bounded(&encoded, size).expect("decodes");
            assert_eq!(decoded, data, "size {size}");
        }
    }

    #[test]
    fn rle_blocks_roundtrip_and_are_small() {
        let data = vec![7u8; 50_000];
        let encoded = compress(&data);
        assert!(encoded.len() < 32, "RLE frame is compact: {}", encoded.len());
        assert_eq!(decompress_bounded(&encoded, data.len()).unwrap(), data);
    }

    #[test]
    fn output_is_bounded() {
        let data = vec![1u8; 10_000];
        let encoded = compress(&data);
        let err = decompress_bounded(&encoded, 100).unwrap_err();
        assert!(err.contains("too large"), "{err}");
    }

    #[test]
    fn garbage_fails_closed() {
        assert!(decompress_bounded(b"not a zstd frame", 1000).is_err());
        assert!(decompress_bounded(&[], 1000).is_err());
    }
}
