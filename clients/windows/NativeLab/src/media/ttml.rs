// 流式读取 TTML 的逐词时间和声部，拒绝 DTD 与外部实体，支持 dur 与缺省 p@begin 回退，避免把和声误拼到主行。

use super::{
    timed::{is_redundant_translation, timestamp},
    Line, MAX_CHARS, MAX_LINES,
};
use quick_xml::{escape::resolve_xml_entity, events::Event, Reader};

#[derive(Clone, Copy, Default)]
enum Role {
    #[default]
    Plain,
    Word(usize),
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
    }
}

fn finish(mut line: Line, lines: &mut Vec<Line>) {
    line.compose_text();
    if line.translation.trim() == "//" || is_redundant_translation(&line.text, &line.translation) {
        line.translation.clear();
    }
    if line.roman.trim() == "//" {
        line.roman.clear();
    }
    if !line.text.is_empty() && lines.len() < MAX_LINES {
        lines.push(line);
    }
}

pub(super) fn parse(raw: &str) -> Option<Vec<Line>> {
    let mut xml = Reader::from_str(raw);
    let mut lines = Vec::new();
    let mut line: Option<Line> = None;
    let mut p_meta: Option<(Option<f64>, Option<f64>, Option<f64>)> = None;
    let mut roles = Vec::new();
    let mut parent = None;
    loop {
        let (active, _) = roles.last().copied().unwrap_or_default();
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
                let mut dur = None;
                let mut secondary = false;
                let mut backing = false;
                for attr in tag.attributes() {
                    let attr = attr.ok()?;
                    let value = attr.value.as_ref();
                    match attr.key.local_name().as_ref() {
                        "begin" => start = timestamp(value),
                        "end" => stop = timestamp(value),
                        "dur" => dur = timestamp(value),
                        "agent" => secondary = value.trim().eq_ignore_ascii_case("v2"),
                        "role" => {
                            here = match value {
                                "x-bg" => {
                                    backing = true;
                                    Role::Plain
                                }
                                "x-translation" => Role::Translation,
                                "x-roman" | "x-romanization" => Role::Roman,
                                _ => active,
                            }
                        }
                        _ => {}
                    }
                }
                let resolved_stop = stop.or_else(|| start.zip(dur).map(|(b, d)| b + d));
                let mut restore = false;
                if tag.local_name().as_ref() == "p" {
                    if line.is_some() {
                        return None;
                    }
                    // 允许 <p> 省略 begin，待闭合时回退至首个带时间的子 <span>。
                    p_meta = Some((start, stop, dur));
                    line = Some(Line {
                        begin: start.unwrap_or(0.),
                        end: resolved_stop.unwrap_or_else(|| start.unwrap_or(0.) + 4.),
                        secondary,
                        backing,
                        ..Default::default()
                    });
                } else if tag.local_name().as_ref() == "span" && matches!(here, Role::Plain) {
                    if backing && line.as_ref().is_some_and(|l| !l.backing) {
                        let primary = line.take()?;
                        // 无显式边界的容器在闭合时采用子音节范围，纯文本继承段落。
                        line = Some(Line {
                            begin: start.unwrap_or(primary.begin),
                            end: resolved_stop.unwrap_or(primary.end),
                            backing: true,
                            secondary: primary.secondary,
                            ..Default::default()
                        });
                        parent = Some((primary, start, resolved_stop));
                        restore = true;
                    } else if let (Some(item), Some(begin)) = (&mut line, start) {
                        if item.parts.len() >= MAX_CHARS {
                            return None;
                        }
                        here = Role::Word(item.parts.len());
                        item.parts.push((
                            begin,
                            resolved_stop.unwrap_or(begin + 0.2).max(begin + 0.001),
                            String::new(),
                        ));
                    }
                }
                roles.push((here, restore));
            }
            Event::End(tag) => {
                let (_, restore) = roles.pop()?;
                if restore {
                    let (primary, start, stop) = parent.take()?;
                    let mut bg = line.take()?;
                    if let Some(first) = bg.parts.first() {
                        bg.begin = start.unwrap_or(first.0);
                        bg.end = stop.unwrap_or(first.1);
                    } else if start.is_some() && stop.is_some() {
                        bg.parts
                            .push((bg.begin, bg.end, std::mem::take(&mut bg.text)));
                    }
                    finish(bg, &mut lines);
                    line = Some(primary);
                } else if tag.local_name().as_ref() == "p" {
                    let meta = p_meta.take();
                    if let Some(mut item) = line.take() {
                        let (p_start, p_stop, p_dur) = meta.unwrap_or((None, None, None));
                        let effective_start = p_start.or_else(|| item.parts.first().map(|p| p.0));
                        if let Some(begin) = effective_start {
                            item.begin = begin;
                            let resolved_end = p_stop
                                .or_else(|| p_dur.map(|d| begin + d))
                                .unwrap_or(begin + 4.);
                            item.end = resolved_end.max(begin + 0.1);
                            finish(item, &mut lines);
                        }
                    }
                }
                if lines.len() >= MAX_LINES {
                    break;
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
