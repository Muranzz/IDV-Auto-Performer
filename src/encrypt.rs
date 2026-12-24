//! `.dms` sheet encryption, ported 1:1 from `Encrypt.ahk`.
//!
//! File layout (little-endian):
//! ```text
//! [0..8)    magic: 0x80 0xFE 'd' 'o' 'm' 'i' 's' 'o'
//! [8..12)   random key bytes (r0..r3)
//! [12..14)  plaintext byte length  (u16 LE)
//! [14..16)  ciphertext byte length (u16 LE)
//! [16..)    plaintext bytes
//!           ciphertext bytes (XOR with key)
//! ```
//! Key derivation:
//! ```text
//! enc_key   = [0xAA, 0x55, 0xDE, 0xAD]; enc_key[i % 4] ^= plaintext[i]
//! cipher_key[j] = random_key[j] ^ enc_key[j]
//! ciphertext[i] ^= cipher_key[i % 4]
//! ```

pub const MAGIC: [u8; 8] = [0x80, 0xFE, b'd', b'o', b'm', b'i', b's', b'o'];
const ENC_KEY_INIT: [u8; 4] = [0xAA, 0x55, 0xDE, 0xAD];

/// `Encrypt_dms_valid`: does any line contain `======`?
pub fn has_publish_mark(text: &str) -> bool {
    text.split('\n')
        .any(|line| line.trim_end_matches(['\r', ' ', '\t']).contains("======"))
}

/// `is_dms_file`: check the 8-byte magic header.
pub fn is_dms_bytes(data: &[u8]) -> bool {
    data.len() >= 8 && data[..8] == MAGIC
}

/// Split text into lines the way AHK `Loop, Parse, v, `n, `r` does:
/// `\n` separates fields, `\r` is omitted from both ends, and a trailing
/// newline does not produce an extra empty field.
pub fn ahk_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').map(|l| l.trim_matches('\r')).collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines
}

/// `dms_parser`: split a sheet with a `======` divider into (comment, sheet).
/// Mirrors the original quirk: without a divider it returns `("", text)`.
pub fn dms_parser(text: &str) -> (String, String) {
    let mut comment = String::new();
    let mut sheet = String::new();
    let mut is_sheet = false;
    for line in ahk_lines(text) {
        if line.contains("======") {
            is_sheet = true;
            continue;
        }
        if !is_sheet {
            comment.push_str(line);
            comment.push_str("\r\n");
        } else {
            sheet.push_str(line);
            sheet.push_str("\r\n");
        }
    }
    if !is_sheet {
        return (String::new(), comment);
    }
    (comment, sheet)
}

/// `Decrypt_file`: returns (plaintext, ciphertext-as-UTF-8) for a valid `.dms`.
pub fn decrypt_dms(data: &[u8]) -> Option<(String, String)> {
    if !is_dms_bytes(data) || data.len() < 16 {
        return None;
    }
    let plain_len = u16::from_le_bytes([data[12], data[13]]) as usize;
    let cipher_len = u16::from_le_bytes([data[14], data[15]]) as usize;
    if data.len() < 16 + plain_len + cipher_len {
        return None;
    }
    let plaintext = &data[16..16 + plain_len];
    let ciphertext = &data[16 + plain_len..16 + plain_len + cipher_len];

    let mut enc_key = ENC_KEY_INIT;
    for (i, b) in plaintext.iter().enumerate() {
        enc_key[i & 0x3] ^= *b;
    }
    let mut cipher_key = [0u8; 4];
    for j in 0..4 {
        cipher_key[j] = data[8 + j] ^ enc_key[j];
    }
    let decrypted: Vec<u8> = ciphertext
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ cipher_key[i & 0x3])
        .collect();

    Some((
        String::from_utf8_lossy(plaintext).into_owned(),
        String::from_utf8_lossy(&decrypted).into_owned(),
    ))
}

/// Byte lengths of the plaintext (before `======`) and ciphertext (after it)
/// sections, including the `\r\n` that [`encrypt_dms`] appends to each line.
pub fn dms_section_lengths(text: &str) -> (usize, usize) {
    let mut plain_len = 0usize;
    let mut cipher_len = 0usize;
    let mut cipher = false;
    for line in ahk_lines(text) {
        if line.contains("======") {
            cipher = true;
            continue;
        }
        let target = if cipher { &mut cipher_len } else { &mut plain_len };
        *target += line.len() + 2;
    }
    (plain_len, cipher_len)
}

/// `Encrypt_dms_enc`: encrypt the part after the `======` divider.
/// The parts before the divider stay in plain text (comment / metadata).
///
/// The `.dms` header stores both section lengths as `u16`; sections larger
/// than 65535 bytes are rejected instead of silently truncating the header
/// and producing a corrupt file.
pub fn encrypt_dms(text: &str, random_key: [u8; 4]) -> Result<Vec<u8>, String> {
    let (plain_len, cipher_len) = dms_section_lengths(text);
    if plain_len > u16::MAX as usize || cipher_len > u16::MAX as usize {
        return Err(format!(
            "谱面过大，无法加密发布：明文段 {plain_len} 字节、密文段 {cipher_len} 字节，单项上限为 {} 字节。请拆分或精简谱面。",
            u16::MAX
        ));
    }

    let mut plaintext: Vec<u8> = Vec::new();
    let mut ciphertext: Vec<u8> = Vec::new();
    let mut cipher = false;
    for line in ahk_lines(text) {
        if line.contains("======") {
            cipher = true;
            continue;
        }
        let target = if cipher { &mut ciphertext } else { &mut plaintext };
        target.extend_from_slice(line.as_bytes());
        target.extend_from_slice(b"\r\n");
    }

    debug_assert_eq!(plaintext.len(), plain_len);
    debug_assert_eq!(ciphertext.len(), cipher_len);

    let mut head = [0u8; 16];
    head[..8].copy_from_slice(&MAGIC);
    head[8..12].copy_from_slice(&random_key);
    let pl = (plain_len as u16).to_le_bytes();
    let cl = (cipher_len as u16).to_le_bytes();
    head[12] = pl[0];
    head[13] = pl[1];
    head[14] = cl[0];
    head[15] = cl[1];

    let mut enc_key = ENC_KEY_INIT;
    for (i, b) in plaintext.iter().enumerate() {
        enc_key[i & 0x3] ^= *b;
    }
    let mut cipher_key = [0u8; 4];
    for j in 0..4 {
        cipher_key[j] = random_key[j] ^ enc_key[j];
    }
    for (i, b) in ciphertext.iter_mut().enumerate() {
        *b ^= cipher_key[i & 0x3];
    }

    let mut out = Vec::with_capacity(16 + plain_len + cipher_len);
    out.extend_from_slice(&head);
    out.extend_from_slice(&plaintext);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Pick a non-existing `.dms` path in `dir` for `base_name`
/// (`base_name.dms`, `base_name_2.dms`, ...), avoiding same-second overwrites.
pub fn unique_publish_path(dir: &std::path::Path, base_name: &str) -> std::path::PathBuf {
    let first = dir.join(format!("{base_name}.dms"));
    if !first.exists() {
        return first;
    }
    for n in 2..=9999u32 {
        let candidate = dir.join(format!("{base_name}_{n}.dms"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{base_name}_{}.dms", crate::win::local_time().milliseconds))
}

/// Small non-cryptographic RNG for the 4-byte header key (the original used
/// `Random, rands, 0x00, 0xFF`; the cipher is obfuscation, not security).
pub fn random_key() -> [u8; 4] {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678);
    let mut x = nanos ^ ((std::process::id() as u64) << 32) ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = [0u8; 4];
    for v in out.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *v = (x & 0xFF) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_mark_detection() {
        assert!(has_publish_mark("comment\n======\n1 2 3"));
        assert!(!has_publish_mark("comment\n1 2 3"));
    }

    #[test]
    fn dms_parser_splits_at_divider() {
        let (comment, sheet) = dms_parser("hello\n======\n1 2\n3\r\n");
        assert_eq!(comment, "hello\r\n");
        assert_eq!(sheet, "1 2\r\n3\r\n");
        let (a, b) = dms_parser("no divider");
        assert_eq!(a, "");
        assert_eq!(b, "no divider\r\n");

        // trailing newline must not create an extra blank line
        let (c, d) = dms_parser("x\n======\n1\n");
        assert_eq!(c, "x\r\n");
        assert_eq!(d, "1\r\n");
    }

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let src = "author: test\n=======================\n1=C\nbpm=120\n1 2 3 4\r\n";
        let enc = encrypt_dms(src, [0x11, 0x22, 0x33, 0x44]).unwrap();
        assert!(is_dms_bytes(&enc));
        let (plain, cipher) = decrypt_dms(&enc).unwrap();
        assert_eq!(plain, "author: test\r\n");
        assert_eq!(cipher, "1=C\r\nbpm=120\r\n1 2 3 4\r\n");
        assert!(!cipher.contains("bpm=120") || enc.windows(7).all(|w| w != b"bpm=120"));
    }

    #[test]
    fn encrypt_rejects_sections_over_u16_limit() {
        // Ciphertext section over 65535 bytes.
        let huge_sheet = format!("title\n======\n{}", "1 ".repeat(40_000));
        let err = encrypt_dms(&huge_sheet, [1, 2, 3, 4]).unwrap_err();
        assert!(err.contains("65535"));
        assert!(err.contains("密文段"));

        // Plaintext (comment) section over 65535 bytes.
        let huge_comment = format!("{}\n======\n1", "a".repeat(65_534));
        let err = encrypt_dms(&huge_comment, [1, 2, 3, 4]).unwrap_err();
        assert!(err.contains("明文段"));
    }

    #[test]
    fn unique_publish_path_avoids_same_second_overwrite() {
        let dir = std::env::temp_dir().join(format!("domiso_publish_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let base = "DoMiSoCipher_20261224120000";
        let first = unique_publish_path(&dir, base);
        assert_eq!(first.file_name().unwrap(), "DoMiSoCipher_20261224120000.dms");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_publish_path(&dir, base);
        assert_eq!(second.file_name().unwrap(), "DoMiSoCipher_20261224120000_2.dms");
        std::fs::write(&second, b"x").unwrap();
        let third = unique_publish_path(&dir, base);
        assert_eq!(third.file_name().unwrap(), "DoMiSoCipher_20261224120000_3.dms");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encrypt_header_matches_original_layout() {
        let src = "ab======\nX";
        let enc = encrypt_dms(src, [1, 2, 3, 4]).unwrap();
        assert_eq!(&enc[..8], &MAGIC);
        assert_eq!(&enc[8..12], &[1, 2, 3, 4]);
        // plaintext "ab======\r\n"? No: the divider line is dropped, "ab======\n" is divider line too.
        // Here the only line is a divider, so plaintext is empty and ciphertext is "X\r\n".
        let plain_len = u16::from_le_bytes([enc[12], enc[13]]) as usize;
        let cipher_len = u16::from_le_bytes([enc[14], enc[15]]) as usize;
        assert_eq!(plain_len, 0);
        assert_eq!(cipher_len, 3);
        assert_eq!(enc.len(), 16 + plain_len + cipher_len);
    }
}