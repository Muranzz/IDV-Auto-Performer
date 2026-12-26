use super::*;
pub(super) fn dump_file(input: &Path, output: &Path) -> Result<(), String> {
    if same_path(input, output) {
        return Err("输出路径与源文件重复".into());
    }
    let data = std::fs::read(input).map_err(|e| e.to_string())?;
    // 离线检查可读取超过曲库大小限制的文本谱。损坏的二进制谱仍需报错。
    let content = if data.len() >= sheet_io::MAX_SHEET_BYTES && !encrypt::is_dms_bytes(&data) {
        sheet_io::playable_body(&sheet_io::decode_text_bytes(&data))
    } else {
        sheet_io::load_from_bytes(&data)?.body
    };
    let parsed = parse_sheet(&content, 0);

    let mut json = String::new();
    json.push_str("{\n");
    json.push_str(&format!("  \"beats\": {},\n", json_num(parsed.total_beats)));
    json.push_str(&format!("  \"note_count\": {},\n", parsed.note_count));
    json.push_str(&format!("  \"fit_count\": {},\n", parsed.fit_count));
    json.push_str(&format!(
        "  \"status\": \"{}\",\n",
        parsed.status_text().replace('"', "\\\"")
    ));

    json.push_str("  \"notes\": [");
    for (i, n) in parsed.notes.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        let note = match n.note {
            Some(c) => format!("\"{c}\""),
            None => "null".to_string(),
        };
        json.push_str(&format!("[{},{},{}]", n.delay, n.time, note));
    }
    json.push_str("],\n");

    json.push_str("  \"midi\": {");
    for (i, (offset, events)) in parsed.timeline.map.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!("\n    \"{offset}\": ["));
        for (j, ev) in events.iter().enumerate() {
            if j > 0 {
                json.push(',');
            }
            match ev {
                sheet::MidiEvent::Instrument(sound) => {
                    json.push_str(&format!("[\"Instrument\",{sound}]"));
                }
                sheet::MidiEvent::NoteOn { index, velocity } => {
                    json.push_str(&format!("[\"NoteOn\",{index},{velocity}]"));
                }
                sheet::MidiEvent::NoteOff { index, velocity } => {
                    json.push_str(&format!("[\"NoteOff\",{index},{velocity}]"));
                }
            }
        }
        json.push(']');
    }
    json.push_str("\n  }\n}\n");

    std::fs::write(output, json).map_err(|e| e.to_string())
}
