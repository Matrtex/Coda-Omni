// 流式读取 TTML 的逐词时间和声部，拒绝 DTD 与外部实体，避免把和声误拼到主行。

use super::{timed::timestamp, Line, MAX_CHARS, MAX_LINES};
use quick_xml::{escape::resolve_xml_entity, events::Event, Reader};

#[derive(Clone, Copy, Default)]
enum Role {
    #[default]
    Plain,
    Word(usize),
    Ignore,
    Translation,
    Roman,
}

fn append(line: &mut Line, role: Role, text: &str) {
    match role {
        Role::Plain => {
            let text = text.replace(['\r', '\n', '\t'], " ");
            if text.trim().is_empty() && !line.parts.is_empty() {
                if let Some((_, _, s)) = line.parts.last_mut() {
                    if !s.ends_with(' ') {
                        s.push(' ');
                    }
                }
            } else {
                line.text.push_str(&text);
            }
        }
        Role::Word(i) => line.parts[i].2.push_str(text),
        Role::Translation => line.translation.push_str(text),
        Role::Roman => line.roman.push_str(text),
        Role::Ignore => {}
    }
}

pub(super) fn parse(raw: &str) -> Option<Vec<Line>> {
    let mut xml = Reader::from_str(raw);
    let mut lines = Vec::new();
    let mut line: Option<Line> = None;
    let mut roles = Vec::new();
    loop {
        let active = roles.last().copied().unwrap_or_default();
        match xml.read_event().ok()? {
            Event::DocType(_) => return None,
            Event::Eof => break,
            Event::Start(tag) => {
                if roles.len() >= 64 {
                    return None;
                }
                let mut here = active;
                let mut start = None;
                let mut stop = None;
                let mut secondary = false;
                for attr in tag.attributes() {
                    let attr = attr.ok()?;
                    let value = attr.value.as_ref();
                    match attr.key.local_name().as_ref() {
                        "begin" => start = timestamp(value),
                        "end" => stop = timestamp(value),
                        "agent" => secondary = value.to_ascii_lowercase().contains("v2"),
                        "role" if !matches!(active, Role::Ignore) => {
                            here = match value {
                                "x-bg" => Role::Ignore,
                                "x-translation" => Role::Translation,
                                "x-roman" => Role::Roman,
                                _ => active,
                            }
                        }
                        _ => {}
                    }
                }
                if tag.local_name().as_ref() == "p" {
                    line = start.map(|begin| Line {
                        begin,
                        end: stop.unwrap_or(begin + 4.).max(begin + 0.1),
                        secondary,
                        ..Default::default()
                    });
                } else if tag.local_name().as_ref() == "span" && matches!(here, Role::Plain) {
                    if let (Some(item), Some(begin)) = (&mut line, start) {
                        if item.parts.len() >= MAX_CHARS {
                            return None;
                        }
                        here = Role::Word(item.parts.len());
                        item.parts.push((
                            begin,
                            stop.unwrap_or(begin + 0.2).max(begin + 0.001),
                            String::new(),
                        ));
                    }
                }
                roles.push(here);
            }
            Event::End(tag) => {
                roles.pop()?;
                if tag.local_name().as_ref() == "p" {
                    if let Some(mut item) = line.take() {
                        item.compose_text();
                        item.text = item.text.trim().to_owned();
                        if !item.text.is_empty() {
                            lines.push(item);
                            if lines.len() >= MAX_LINES {
                                break;
                            }
                        }
                    }
                }
            }
            Event::Text(s) => {
                if let Some(l) = &mut line {
                    append(l, active, &s);
                }
            }
            Event::CData(s) => {
                if let Some(l) = &mut line {
                    append(l, active, &s);
                }
            }
            Event::GeneralRef(r) => {
                if let Some(l) = &mut line {
                    if let Some(c) = r.resolve_char_ref().ok()? {
                        append(l, active, &c.to_string());
                    } else {
                        append(l, active, resolve_xml_entity(&r)?);
                    }
                }
            }
            _ => {}
        }
    }
    Some(lines)
}
