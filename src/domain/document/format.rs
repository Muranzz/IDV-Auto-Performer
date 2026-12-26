//! Plain-text sheet format layer shared by the library, playback and editor.
//!
//! Three source kinds are recognised:
//! * [`SheetSourceKind::PlainTxt`] — a plain `.txt` jianpu file, no `======`
//!   divider; the whole decoded text is the playable body.
//! * [`SheetSourceKind::TextDms`] — an unencrypted `.dms` file whose bytes do
//!   **not** carry the 8-byte DoMiSo magic header; the `======` line splits a
//!   comment (metadata shown in the editor) from the playable body.
//! * [`SheetSourceKind::BinaryDms`] — the original encrypted DoMiSo `.dms`
//!   file, detected by the 8-byte magic and decrypted via `encrypt::decrypt_dms`.
//!
//! All text produced here normalises line breaks to `\n`; comment sections are
//! trimmed of trailing blank lines so [`serialize_text_dms`] round-trips a
//! loaded document idempotently.

use crate::domain::document::codec as encrypt;

/// Reject files at or above this size (aligned with the historical limit).
pub const MAX_SHEET_BYTES: usize = 256 * 1024;

/// Canonical divider line written between the comment and the body of a text
/// `.dms`.
pub const TEXT_DMS_DIVIDER: &str = "==============================";

/// Where a loaded sheet came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetSourceKind {
    /// Plain `.txt` jianpu file, no divider.
    PlainTxt,
    /// Unencrypted `.dms` text (no binary magic header).
    TextDms,
    /// Encrypted DoMiSo binary `.dms`.
    BinaryDms,
}

/// A sheet decoded from bytes, split into the parts the UI / player need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSheet {
    pub kind: SheetSourceKind,
    /// Only [`SheetSourceKind::BinaryDms`] is encrypted.
    pub encrypted: bool,
    /// Comment / metadata above the divider, normalised to `\n` and trimmed of
    /// trailing blank lines. For `BinaryDms` this comes from the first section
    /// returned by `decrypt_dms`.
    pub comment: String,
    /// The single playable jianpu body, normalised to `\n`. Plain `.txt` is the
    /// whole text; text / binary `.dms` use the section after the divider,
    /// falling back to the comment when that section is empty.
    pub body: String,
    /// Text shown in the editor / source viewer. Plain `.txt` keeps the original
    /// decoded text; text / binary `.dms` are re-assembled as
    /// `comment + divider + body` so the representation is round-trip stable.
    pub full_text: String,
}

/// Normalise CRLF / CR to LF and strip a leading UTF BOM character.
fn normalize_text(text: &str) -> String {
    let mut s = text.replace("\r\n", "\n").replace('\r', "\n");
    if s.starts_with('\u{feff}') {
        s.remove(0);
    }
    s
}

/// Decode UTF-16 (LE/BE) bytes, validating that the result is valid UTF-16.
fn decode_utf16(bytes: &[u8], big_endian: bool) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| {
            if big_endian {
                u16::from_be_bytes([c[0], c[1]])
            } else {
                u16::from_le_bytes([c[0], c[1]])
            }
        })
        .collect();
    let mut s = String::from_utf16(&units).ok()?;
    if s.starts_with('\u{feff}') {
        s.remove(0);
    }
    Some(s)
}

/// Decode raw sheet bytes to a `\n`-normalised string.
///
/// Recognises UTF-8 BOM, UTF-16LE BOM (`FF FE`), UTF-16BE BOM (`FE FF`), and
/// — for bytes without a BOM but containing NULs — heuristically detects
/// UTF-16LE / UTF-16BE from where the NUL bytes land. Anything else falls back
/// to lossy UTF-8. A leading BOM character (`U+FEFF`) is removed.
pub fn decode_text_bytes(data: &[u8]) -> String {
    let decoded: String = if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xFE {
        decode_utf16(&data[2..], false)
            .or_else(|| decode_utf16(&data[2..], true))
            .unwrap_or_else(|| String::from_utf8_lossy(&data[2..]).into_owned())
    } else if data.len() >= 2 && data[0] == 0xFE && data[1] == 0xFF {
        decode_utf16(&data[2..], true)
            .or_else(|| decode_utf16(&data[2..], false))
            .unwrap_or_else(|| String::from_utf8_lossy(&data[2..]).into_owned())
    } else if data.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&data[3..]).into_owned()
    } else if data.contains(&0) {
        // No BOM but interleaved NULs: guess UTF-16 endianness from NUL
        // positions. ASCII / BMP UTF-16LE keeps the NUL on the odd byte,
        // UTF-16BE keeps it on the even byte.
        let mut nul_odd = 0usize;
        let mut nul_even = 0usize;
        for (i, &b) in data.iter().enumerate() {
            if b == 0 {
                if i % 2 == 1 {
                    nul_odd += 1;
                } else {
                    nul_even += 1;
                }
            }
        }
        let le_first = nul_odd >= nul_even;
        let decoded = if le_first {
            decode_utf16(data, false).or_else(|| decode_utf16(data, true))
        } else {
            decode_utf16(data, true).or_else(|| decode_utf16(data, false))
        };
        decoded.unwrap_or_else(|| String::from_utf8_lossy(data).into_owned())
    } else {
        String::from_utf8_lossy(data).into_owned()
    };
    normalize_text(&decoded)
}

/// Split a decoded text into (comment, body) using the `======` divider.
///
/// Without a divider the whole text is the body and the comment is empty,
/// mirroring `encrypt::dms_parser`.
pub(crate) fn split_text_divider(text: &str) -> (String, String) {
    if encrypt::has_publish_mark(text) {
        let (comment, body) = encrypt::dms_parser(text);
        let comment = normalize_text(&comment)
            .trim_matches(['\n', '\r'])
            .to_string();
        let body = playable_body(&body).trim_matches(['\n', '\r']).to_string();
        (comment, body)
    } else {
        (String::new(), text.to_string())
    }
}

/// The playable body of a decoded text: after the `======` divider when one
/// exists, otherwise the whole text. Line breaks are normalised to `\n`.
pub fn playable_body(text: &str) -> String {
    let normalized = normalize_text(text);
    if encrypt::has_publish_mark(&normalized) {
        let (_, body) = encrypt::dms_parser(&normalized);
        normalize_text(&body)
    } else {
        normalized
    }
}

/// Load raw sheet bytes into a [`LoadedSheet`].
///
/// Returns a Chinese error string when the file is over the size limit or the
/// bytes carry the binary magic header but fail to decrypt.
pub fn load_from_bytes(data: &[u8]) -> Result<LoadedSheet, String> {
    if data.len() >= MAX_SHEET_BYTES {
        return Err("文件超过 256 KB".to_string());
    }

    if encrypt::is_dms_bytes(data) {
        let (comment_raw, body_raw) =
            encrypt::decrypt_dms(data).ok_or_else(|| "无效的 .dms 加密文件".to_string())?;
        let comment = normalize_text(&comment_raw)
            .trim_matches(['\n', '\r'])
            .to_string();
        let mut body = playable_body(&body_raw)
            .trim_matches(['\n', '\r'])
            .to_string();
        if body.trim().is_empty() {
            body = comment.clone();
        }
        let full_text = serialize_text_dms(&comment, &body);
        return Ok(LoadedSheet {
            kind: SheetSourceKind::BinaryDms,
            encrypted: true,
            comment,
            body,
            full_text,
        });
    }

    let text = decode_text_bytes(data);
    if encrypt::has_publish_mark(&text) {
        let (comment, body) = split_text_divider(&text);
        let full_text = serialize_text_dms(&comment, &body);
        Ok(LoadedSheet {
            kind: SheetSourceKind::TextDms,
            encrypted: false,
            comment,
            body,
            full_text,
        })
    } else {
        Ok(LoadedSheet {
            kind: SheetSourceKind::PlainTxt,
            encrypted: false,
            comment: String::new(),
            body: text.clone(),
            full_text: text,
        })
    }
}

/// Canonical text `.dms` serialization: cleaned comment lines, the divider,
/// then the body trimmed of surrounding newlines.
///
/// Idempotent: for a document produced by [`load_from_bytes`], calling this
/// with `loaded.comment` and `loaded.body` reproduces the canonical
/// [`LoadedSheet::full_text`].
pub fn serialize_text_dms(comment: &str, body: &str) -> String {
    let comment_lines: Vec<&str> = comment
        .split('\n')
        .filter(|l| !encrypt::is_divider(l))
        .collect();
    let mut start = 0usize;
    let mut end = comment_lines.len();
    while start < end && comment_lines[start].trim().is_empty() {
        start += 1;
    }
    while end > start && comment_lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    let body = body.trim_matches(['\n', '\r']);

    let mut out = String::new();
    if start < end {
        out.push_str(&comment_lines[start..end].join("\n"));
        out.push('\n');
    }
    out.push_str(TEXT_DMS_DIVIDER);
    out.push('\n');
    out.push_str(body);
    out.push('\n');
    out
}

/// Serialize the editor's current text back to a document in the same kind as
/// the source.
///
/// * [`SheetSourceKind::PlainTxt`] keeps the plain text unchanged when it has no
///   divider (it is not upgraded to `.dms`); a divider present in the editor is
///   normalized through [`serialize_text_dms`].
/// * [`SheetSourceKind::TextDms`] keeps a divider if the editor text has one;
///   otherwise the `fallback_comment` is used as the comment section.
/// * [`SheetSourceKind::BinaryDms`] is defensive: callers do not re-save an
///   encrypted sheet through this, so it is treated like `TextDms`.
pub fn serialize_edited_document(
    kind: SheetSourceKind,
    editor_text: &str,
    fallback_comment: &str,
) -> String {
    let editor = normalize_text(editor_text);
    match kind {
        SheetSourceKind::PlainTxt => {
            if !encrypt::has_publish_mark(&editor) {
                return editor;
            }
            let (comment, body) = split_text_divider(&editor);
            serialize_text_dms(&comment, &body)
        }
        SheetSourceKind::TextDms | SheetSourceKind::BinaryDms => {
            if encrypt::has_publish_mark(&editor) {
                let (comment, body) = split_text_divider(&editor);
                serialize_text_dms(&comment, &body)
            } else {
                serialize_text_dms(fallback_comment, &editor)
            }
        }
    }
}

/// Default comment block for a title:
/// `标题：{title}\n格式版本：1`.
pub fn default_comment_for_title(title: &str) -> String {
    format!("标题：{}\n格式版本：1", title.trim())
}

/// Export a text `.dms`. `comment_hint` (trimmed) wins when non-empty;
/// otherwise a generated comment with the title and source stamp is used.
pub fn export_text_dms(comment_hint: &str, title_hint: &str, body: &str) -> String {
    let comment = {
        let hint = comment_hint.trim();
        if hint.is_empty() {
            format!(
                "{}\n来源：IDV Auto Performer",
                default_comment_for_title(title_hint)
            )
        } else {
            hint.to_string()
        }
    };
    serialize_text_dms(&comment, body)
}

/// 导出以当前编辑文本为准。没有分隔线的 TXT 也可以生成完整的 DMS 文档。
pub fn prepare_export(editor: &str, fallback_comment: &str, title: &str) -> Result<String, String> {
    let text = normalize_text(editor);
    let (header, body) = split_text_divider(&text);
    if body.trim().is_empty() {
        return Err("乐谱正文为空，请先填写简谱再导出。".into());
    }
    let header = if encrypt::has_publish_mark(&text) {
        &header
    } else {
        fallback_comment
    };
    Ok(export_text_dms(header, title, &body))
}

/// Whether the body contains a standalone jianpu token whose digit is `0`.
///
/// Leading bracket / arpeggio prefixes (`(`, `{`, `~`) are stripped before the
/// token is matched so `(0`, `{0` or `~0` are recognised too. This only
/// detects the zero note; playback behaviour of `0` in `crate::domain::score` is unchanged.
pub fn has_zero_tokens(body: &str) -> bool {
    for tok in body.split([' ', '\t', '\r', '\n']) {
        let t = tok.trim_matches(['(', '{', '~']);
        if let Some(n) = crate::domain::score::parse_note_token(t) {
            if n.digit == 0 {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_txt_loads_whole_text_as_body() {
        let data = "1=G\nbpm=100\n1 2 3 4\n".as_bytes();
        let loaded = load_from_bytes(data).unwrap();
        assert_eq!(loaded.kind, SheetSourceKind::PlainTxt);
        assert!(!loaded.encrypted);
        assert!(loaded.comment.is_empty());
        assert_eq!(loaded.body, "1=G\nbpm=100\n1 2 3 4\n");
        assert_eq!(loaded.full_text, loaded.body);
    }

    #[test]
    fn text_dms_splits_comment_and_body_and_round_trips() {
        let src = "曲名：测试\n作者：佚名\n==============================\n1=G\nbpm=100\n3 4 5 6\n";
        let loaded = load_from_bytes(src.as_bytes()).unwrap();
        assert_eq!(loaded.kind, SheetSourceKind::TextDms);
        assert!(!loaded.encrypted);
        assert_eq!(loaded.comment, "曲名：测试\n作者：佚名");
        assert_eq!(loaded.body, "1=G\nbpm=100\n3 4 5 6");
        // Idempotent round-trip: serialize the loaded parts and compare bytes.
        let reserialized = serialize_text_dms(&loaded.comment, &loaded.body);
        assert_eq!(reserialized, loaded.full_text);
        let again = load_from_bytes(reserialized.as_bytes()).unwrap();
        assert_eq!(again, loaded);
    }

    #[test]
    fn text_dms_trims_trailing_comment_blanks_and_divider_lines() {
        let src = "标题：x\n==============================\n\n======\n1=C\nbpm=80\n1 2\n\n\n";
        let loaded = load_from_bytes(src.as_bytes()).unwrap();
        assert_eq!(loaded.comment, "标题：x");
        assert_eq!(loaded.body, "1=C\nbpm=80\n1 2");
        let again =
            load_from_bytes(serialize_text_dms(&loaded.comment, &loaded.body).as_bytes()).unwrap();
        assert_eq!(again, loaded);
    }

    #[test]
    fn binary_dms_is_encrypted_and_falls_back_to_comment() {
        let src = "作者：测试\n=======================\n1=C\nbpm=120\n1 2 3 4\n";
        let bytes = encrypt::encrypt_dms(src, [0x11, 0x22, 0x33, 0x44]).unwrap();
        let loaded = load_from_bytes(&bytes).unwrap();
        assert_eq!(loaded.kind, SheetSourceKind::BinaryDms);
        assert!(loaded.encrypted);
        assert_eq!(loaded.comment, "作者：测试");
        assert_eq!(loaded.body, "1=C\nbpm=120\n1 2 3 4");
        assert_eq!(
            load_from_bytes(serialize_text_dms(&loaded.comment, &loaded.body).as_bytes())
                .unwrap()
                .body,
            loaded.body
        );
    }

    #[test]
    fn decode_text_bytes_handles_boms_and_utf16() {
        // UTF-8 BOM
        let mut u8bom = vec![0xEF, 0xBB, 0xBF];
        u8bom.extend("1=C\nbpm=72\n".as_bytes());
        assert_eq!(decode_text_bytes(&u8bom), "1=C\nbpm=72\n");

        // UTF-16LE BOM
        let mut le = vec![0xFF, 0xFE];
        le.extend("1=C\nbpm=72\n".encode_utf16().flat_map(|u| u.to_le_bytes()));
        assert_eq!(decode_text_bytes(&le), "1=C\nbpm=72\n");

        // UTF-16BE BOM
        let mut be = vec![0xFE, 0xFF];
        be.extend("1=C\nbpm=72\n".encode_utf16().flat_map(|u| u.to_be_bytes()));
        assert_eq!(decode_text_bytes(&be), "1=C\nbpm=72\n");

        // UTF-16LE without BOM: heuristic from NUL positions.
        let raw: Vec<u8> = "1=C\nbpm=72\n"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(decode_text_bytes(&raw), "1=C\nbpm=72\n");
    }

    #[test]
    fn oversize_bytes_rejected() {
        let data = vec![b'a'; MAX_SHEET_BYTES];
        assert!(load_from_bytes(&data).is_err());
    }

    #[test]
    fn serialize_edited_document_keeps_plain_txt_plain() {
        let plain = "1=C\nbpm=90\n1 2 |\n";
        let out = serialize_edited_document(SheetSourceKind::PlainTxt, plain, "备用注释");
        assert_eq!(out, plain);
        // A divider the user added is normalized through the dms serializer.
        let with_divider = "标题：y\n==============================\n1=C\n1 2\n";
        let out = serialize_edited_document(SheetSourceKind::PlainTxt, with_divider, "备用注释");
        assert!(out.contains(TEXT_DMS_DIVIDER));
    }

    #[test]
    fn serialize_edited_document_uses_fallback_comment_without_divider() {
        let out = serialize_edited_document(
            SheetSourceKind::TextDms,
            "1=C\nbpm=60\n1 2\n",
            "标题：备用\n格式版本：1",
        );
        assert!(out.starts_with("标题：备用\n格式版本：1\n"));
        assert!(out.contains(TEXT_DMS_DIVIDER));
    }

    #[test]
    fn export_text_dms_builds_generated_comment_when_hint_empty() {
        let out = export_text_dms("", "我的曲子", "1=C\n1 2\n");
        assert!(out.starts_with("标题：我的曲子\n格式版本：1\n来源：IDV Auto Performer\n"));
        let out = export_text_dms("自定义注释", "我的曲子", "1=C\n1 2\n");
        assert!(out.starts_with("自定义注释\n"));
    }

    #[test]
    fn zero_token_detection_recognizes_prefixed_zeroes() {
        assert!(has_zero_tokens("1 2 0 3"));
        assert!(has_zero_tokens("( 0 3 5 )"));
        assert!(has_zero_tokens("(0// 3//)"));
        assert!(has_zero_tokens("~0 -1"));
        assert!(has_zero_tokens("1=C\nbpm=100\n0 0 |"));
        assert!(!has_zero_tokens("1 2 3 4 5 6 7"));
        assert!(!has_zero_tokens("1=G\nbpm=100\n"));
    }
}
