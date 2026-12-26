use crate::domain::document::{codec as encrypt, format as sheet_io};
pub(crate) use crate::infra::storage::exports::{checked_stem, write_copy};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Editable,
    Encrypted,
}

impl Format {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Editable => "导出未加密 DMS",
            Self::Encrypted => "导出加密 DMS",
        }
    }

    pub(crate) fn render(self, text: String) -> Result<Vec<u8>, String> {
        let bytes = match self {
            Self::Editable => text.into_bytes(),
            Self::Encrypted => {
                encrypt::encrypt_dms(&text, crate::infra::storage::exports::random_key())?
            }
        };
        if bytes.len() >= sheet_io::MAX_SHEET_BYTES {
            return Err("文件达到乐谱库的 256 KiB 上限，请精简或分段后导出。".into());
        }
        Ok(bytes)
    }
}
