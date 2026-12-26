//! DMS 明文头部。只解释已约定的单行数据，正文、路径和外部资源不参与解析。
use super::{codec as encrypt, format as sheet_io};
use crate::domain::score as sheet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Title,
    Author,
    Composer,
    Arranger,
    Performer,
    Instrument,
    Source,
    License,
    Description,
}
use Field::*;

pub const FIELDS: [Field; 9] = [
    Title,
    Author,
    Composer,
    Arranger,
    Performer,
    Instrument,
    Source,
    License,
    Description,
];

impl Field {
    fn names(self) -> &'static [&'static str] {
        match self {
            Title => &["标题", "曲名", "乐曲", "演奏乐曲", "title", "song"],
            Author => &["作者", "制谱", "制谱者", "谱师", "author", "transcriber"],
            Composer => &["作曲", "作曲者", "composer"],
            Arranger => &["编曲", "编曲者", "arranger"],
            Performer => &["演奏", "演奏者", "原奏", "performer", "artist"],
            Instrument => &[
                "试听音色",
                "音色",
                "乐器",
                "演奏乐器",
                "演奏音色",
                "instrument",
                "program",
            ],
            Source => &["来源", "出处", "source"],
            License => &["许可", "授权", "许可证", "license"],
            Description => &["说明", "简介", "备注", "description", "comment"],
        }
    }

    pub fn label(self) -> &'static str {
        self.names()[0]
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct SongInfo {
    values: [String; FIELDS.len()],
}

fn field_line(line: &str, first: bool) -> Option<(Field, &str)> {
    let line = line.trim().trim_start_matches('\u{feff}').trim_start();
    let content = line.trim_start_matches('#').trim_start();
    if let Some((key, val)) = content.split_once(['：', ':', '=']) {
        if let Some(field) = FIELDS
            .into_iter()
            .find(|f| f.names().iter().any(|n| n.eq_ignore_ascii_case(key.trim())))
        {
            return Some((field, val.trim()));
        }
        return None;
    }
    // 早期 MIDI 转换器只在首行使用 Markdown 标题。
    if first && line.starts_with("# ") && !content.starts_with("MIDI 导入 ·") {
        return Some((Title, content));
    }
    None
}

impl SongInfo {
    pub fn parse(header: &str) -> Self {
        let mut info = Self::default();
        for (i, line) in header.trim().lines().enumerate() {
            if encrypt::is_divider(line) {
                break;
            }
            if let Some((field, value)) = field_line(line, i == 0) {
                *info.value_mut(field) = value.to_string();
            }
        }
        info
    }

    pub fn from_document(text: &str) -> Self {
        let mut end = 0;
        for line in text.split_inclusive('\n') {
            if encrypt::is_divider(line) {
                return Self::parse(&text[..end]);
            }
            end += line.len();
        }
        Self::default()
    }

    pub fn value(&self, f: Field) -> &str {
        &self.values[f as usize]
    }
    pub fn value_mut(&mut self, f: Field) -> &mut String {
        &mut self.values[f as usize]
    }
    pub fn title(&self) -> &str {
        self.value(Title)
    }
    pub fn search_text(&self) -> String {
        self.values.join(" ")
    }
    pub fn credits(&self) -> String {
        [Author, Performer, Composer, Arranger]
            .into_iter()
            .filter(|&f| !self.value(f).is_empty())
            .map(|f| format!("{} {}", f.label(), self.value(f)))
            .collect::<Vec<_>>()
            .join("   ·   ")
    }

    pub fn audition_program(&self, temporary: Option<u8>, default: u8) -> u8 {
        temporary
            .or_else(|| self.program())
            .unwrap_or(default.min(127))
    }

    pub fn program(&self) -> Option<u8> {
        let name = self.value(Instrument).trim();
        if name.is_empty() {
            return None;
        }
        let presets = &sheet::midi_data().instruments;
        let idx = match name {
            "钢琴" | "大钢琴" => 0,
            _ if name.eq_ignore_ascii_case("piano") => 0,
            _ => name.parse::<usize>().ok().or_else(|| {
                presets.iter().position(|s| {
                    let (_, names) = s.split_once('.').unwrap_or(("", s));
                    s.eq_ignore_ascii_case(name)
                        || names
                            .split('|')
                            .any(|n| n.trim().eq_ignore_ascii_case(name))
                })
            })?,
        };
        (idx < presets.len()).then_some(idx as u8)
    }

    /// 只重写有变化的字段。旧别名、未知注释和版本行均可原样往返。
    pub fn apply(&self, text: &str) -> Result<String, &'static str> {
        let before = Self::from_document(text);
        let changed = |f| before.value(f) != self.value(f).trim();
        if !FIELDS.into_iter().any(changed) {
            return Ok(text.to_string());
        }
        let (header, body) = sheet_io::split_text_divider(text);
        let mut lines = Vec::new();
        for (i, line) in header.lines().enumerate() {
            if !field_line(line, i == 0).is_some_and(|(f, _)| changed(f)) {
                lines.push(line.to_owned());
            }
        }
        for field in FIELDS {
            let value = self.value(field).trim();
            if !changed(field) || value.is_empty() {
                continue;
            }
            if value.contains(['\r', '\n', '\0']) || value.contains("======") {
                return Err("请使用单行内容，字段中不能包含连续六个等号。");
            }
            let line = format!("{}：{}", field.label(), value);
            if field == Title {
                lines.insert(0, line)
            } else {
                lines.push(line)
            }
        }
        if !encrypt::has_publish_mark(text) {
            lines.push("格式版本：1".into())
        }
        let doc = sheet_io::serialize_text_dms(&lines.join("\n"), &body);
        if doc.len() >= sheet_io::MAX_SHEET_BYTES {
            return Err("乐谱达到 256 KiB 上限，请缩短内容。");
        }
        Ok(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_header_is_metadata() {
        let info=SongInfo::from_document("\u{feff}# 演奏乐曲 = 曲名\r\n# 作者：甲\r\nArtist:乙\r\nsource: https://example.org/?x=3\r\n  === \r\n作者：丙");
        assert_eq!(info.title(), "曲名");
        assert_eq!(info.value(Author), "甲");
        assert_eq!(info.value(Performer), "乙");
        assert_eq!(info.value(Source), "https://example.org/?x=3");
        assert_eq!(
            SongInfo::from_document("作者：甲\n1=C\n1 2"),
            SongInfo::default()
        );
        assert_eq!(
            SongInfo::from_document("# 老谱\n# MIDI 导入 · 输出\n======\n1").title(),
            "老谱"
        );
        assert_eq!(SongInfo::parse("Title=旧名\n曲名:新名").title(), "新名");
    }
    #[test]
    fn temporary_program_has_priority_and_unknown_instruments_fall_back() {
        let info = SongInfo::parse("乐器：Violin");
        assert_eq!(info.audition_program(Some(0), 7), 0);
        assert_eq!(info.audition_program(None, 7), 40);
        assert_eq!(SongInfo::parse("音色：不存在").audition_program(None, 7), 7);
        assert_eq!(SongInfo::default().audition_program(None, 7), 7);
    }
    #[test]
    fn preset_names_and_ranges() {
        for (idx, label) in sheet::selectable_instruments() {
            for name in label.split_once('.').unwrap().1.split('|') {
                assert_eq!(
                    SongInfo::parse(&format!("音色：{name}")).program(),
                    Some(idx as u8)
                );
            }
        }
        for (s, p) in [
            ("Acoustic Grand Piano", Some(0)),
            ("钢琴", Some(0)),
            ("平台钢琴", Some(0)),
            ("40", Some(40)),
            ("vIoLiN", Some(40)),
            ("小提琴", Some(40)),
            ("127", Some(127)),
            ("枪声", Some(127)),
            ("sci-fi", Some(103)),
            ("128", None),
            ("-1", None),
            ("未知", None),
        ] {
            assert_eq!(SongInfo::parse(&format!("演奏乐器：{s}")).program(), p);
        }
    }
    #[test]
    fn adding_credits_to_plain_text_is_explicit_and_round_trips() {
        let plain = "1=C\nbpm=100\n1 2";
        let mut info = SongInfo::default();
        assert_eq!(info.apply(plain).unwrap(), plain);
        *info.value_mut(Author) = "制谱者".into();
        let doc = info.apply(plain).unwrap();
        let saved =
            sheet_io::serialize_edited_document(sheet_io::SheetSourceKind::PlainTxt, &doc, "");
        let loaded = sheet_io::load_from_bytes(saved.as_bytes()).unwrap();
        assert_eq!(loaded.body, plain);
        assert_eq!(SongInfo::parse(&loaded.comment), info);
        *info.value_mut(Description) = "=".repeat(6);
        assert!(info.apply(plain).is_err());
    }

    #[test]
    fn preserve_header_and_music() {
        let old = "# 原名\n作者=甲\n未知：内容\n# MIDI 导入 · 输出\n===\n1=C\nbpm=100\n1 2";
        let mut info = SongInfo::from_document(old);
        assert_eq!(info.apply(old).unwrap(), old);
        *info.value_mut(Title) = "新名".into();
        *info.value_mut(Instrument) = "40".into();
        let edited = info.apply(old).unwrap();
        assert!(edited.contains("作者=甲\n未知：内容\n# MIDI 导入 · 输出"));
        assert_eq!(SongInfo::from_document(&edited), info);
        for data in [
            edited.as_bytes().to_vec(),
            encrypt::encrypt_dms(&edited, [1, 2, 3, 4]).unwrap(),
            encrypt::encrypt_dms(
                &edited.replace(sheet_io::TEXT_DMS_DIVIDER, "==="),
                [1, 2, 3, 4],
            )
            .unwrap(),
        ] {
            let doc = sheet_io::load_from_bytes(&data).unwrap();
            assert_eq!(SongInfo::parse(&doc.comment), info);
            assert_eq!(doc.body, "1=C\nbpm=100\n1 2");
        }
        info.value_mut(Title).clear();
        assert_eq!(SongInfo::from_document(&info.apply(&edited).unwrap()), info);
        *info.value_mut(Title) = "a\n===\nb".into();
        assert!(info.apply(old).is_err());
    }
}
