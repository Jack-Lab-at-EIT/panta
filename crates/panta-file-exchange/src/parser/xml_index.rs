//! PVD 与并行 VTK 的 UTF-8 XML 索引及同目录树引用规则。

use std::borrow::Cow;
use std::path::Path;

use quick_xml::events::{BytesDecl, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

pub(crate) const MAX_INDEX_BYTES: u64 = 16 * 1024 * 1024;

pub(super) fn open(bytes: &[u8]) -> Result<(Reader<&[u8]>, String), String> {
    check_index_size(bytes.len())?;
    let text =
        std::str::from_utf8(bytes).map_err(|error| format!("invalid XML index UTF-8: {error}"))?;
    if !text.chars().all(is_xml_character) {
        return Err("XML index contains an invalid XML character".to_owned());
    }
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_comments = true;
    reader.config_mut().expand_empty_elements = true;
    if text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .starts_with("<?xml")
    {
        let Event::Decl(declaration) = next_element_event(&mut reader)? else {
            return Err("invalid XML declaration".to_owned());
        };
        validate_declaration(&declaration)?;
    }

    let vtk_file = expect_start(&mut reader, "VTKFile")?;
    let [kind, ..] = attributes(
        &vtk_file,
        [
            b"type",
            b"version",
            b"byte_order",
            b"header_type",
            b"compressor",
        ],
    )?;
    Ok((
        reader,
        kind.ok_or("VTKFile is missing the type attribute")?
            .into_owned(),
    ))
}

pub(super) fn expect_start<'a>(
    reader: &mut Reader<&'a [u8]>,
    name: &str,
) -> Result<BytesStart<'a>, String> {
    match next_element_event(reader)? {
        Event::Start(element) if element.name().as_ref() == name.as_bytes() => Ok(element),
        _ => Err(position_error(reader, &format!("expected <{name}>"))),
    }
}

pub(super) fn expect_end(reader: &mut Reader<&[u8]>, name: &str) -> Result<(), String> {
    match next_element_event(reader)? {
        Event::End(element) if element.name().as_ref() == name.as_bytes() => Ok(()),
        _ => Err(position_error(reader, &format!("expected </{name}>"))),
    }
}

pub(super) fn next_element_event<'a>(reader: &mut Reader<&'a [u8]>) -> Result<Event<'a>, String> {
    loop {
        let event = reader
            .read_event()
            .map_err(|error| format!("XML index byte {}: {error}", reader.error_position()))?;
        match event {
            Event::Comment(_) => continue,
            Event::Text(text) if text.iter().copied().all(is_xml_whitespace) => continue,
            _ => return Ok(event),
        }
    }
}

fn validate_declaration(declaration: &BytesDecl<'_>) -> Result<(), String> {
    let invalid_declaration = || "expected an XML 1.0 declaration with UTF-8 encoding".to_owned();
    let raw = std::str::from_utf8(declaration).map_err(|_| invalid_declaration())?;
    let element = BytesStart::from_content(raw, 3);
    let mut last_attribute = 0;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let name = attribute.key.as_ref();
        check_attribute_separator(&element, name)?;
        last_attribute = match (name, attribute.value.as_ref()) {
            (b"version", b"1.0") if last_attribute == 0 => 1,
            (b"encoding", value) if last_attribute == 1 && value.eq_ignore_ascii_case(b"UTF-8") => {
                2
            }
            (b"standalone", b"yes" | b"no") if matches!(last_attribute, 1 | 2) => 3,
            _ => return Err(invalid_declaration()),
        };
    }
    if last_attribute == 0 {
        return Err(invalid_declaration());
    }
    Ok(())
}

pub(super) fn attributes<'a, const N: usize>(
    element: &'a BytesStart<'_>,
    names: [&[u8]; N],
) -> Result<[Option<Cow<'a, str>>; N], String> {
    let mut values = std::array::from_fn(|_| None);
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let name = attribute.key.as_ref();
        check_attribute_separator(element, name)?;
        let index = names.iter().position(|key| *key == name).ok_or_else(|| {
            format!(
                "unsupported attribute {:?} on {}",
                String::from_utf8_lossy(name),
                String::from_utf8_lossy(element.name().as_ref())
            )
        })?;
        values[index] = Some(attribute_value(element, &attribute)?);
    }
    Ok(values)
}

pub(super) fn metadata_attribute(
    element: &BytesStart<'_>,
    key: &[u8],
) -> Result<Option<String>, String> {
    let mut selected = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let name = attribute.key.as_ref();
        check_attribute_separator(element, name)?;
        let value = attribute_value(element, &attribute)?;
        if name == key {
            selected = Some(value.into_owned());
        }
    }
    Ok(selected)
}

fn attribute_value<'a>(
    element: &BytesStart<'_>,
    attribute: &quick_xml::events::attributes::Attribute<'a>,
) -> Result<Cow<'a, str>, String> {
    if attribute.value.contains(&b'<') {
        return Err("unescaped '<' in XML attribute".to_owned());
    }
    let value = attribute
        .decoded_and_normalized_value(XmlVersion::Implicit1_0, element.decoder())
        .map_err(|error| error.to_string())?;
    if !value.chars().all(is_xml_character) {
        return Err("XML attribute contains an invalid XML character".to_owned());
    }
    Ok(value)
}

fn check_attribute_separator(element: &[u8], name: &[u8]) -> Result<(), String> {
    // quick-xml 的属性迭代器接受没有空白分隔的相邻属性。
    let separator = element
        .subslice_range(name)
        .and_then(|range| range.start.checked_sub(1))
        .and_then(|index| element.get(index).copied());
    if !separator.is_some_and(is_xml_whitespace) {
        return Err("XML index attributes must be separated by whitespace".to_owned());
    }
    Ok(())
}

fn is_xml_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

pub(super) fn position_error(reader: &Reader<&[u8]>, message: &str) -> String {
    format!("XML index byte {}: {message}", reader.buffer_position())
}

pub(super) fn is_portable_reference(file: &str, suffix: &str) -> bool {
    !(file.chars().any(|character| {
        character.is_control()
            || !is_xml_character(character)
            || matches!(character, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
    }) || file.split('/').any(|part| {
        part != "." && (part.is_empty() || part.ends_with(['.', ' ']) || windows_device_name(part))
    }) || !file
        .rsplit('/')
        .next()
        .and_then(|component| Path::new(component).extension())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(suffix)))
}

fn windows_device_name(component: &str) -> bool {
    // Windows 将设备名及其带扩展名的变体保留在全部目录中。
    let (stem, _) = component.split_once('.').unwrap_or((component, ""));
    let stem = stem.trim_end_matches(' ').to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

pub(crate) fn check_index_size(bytes: usize) -> Result<(), String> {
    if bytes as u64 > MAX_INDEX_BYTES {
        return Err(format!("XML index exceeds {MAX_INDEX_BYTES} bytes"));
    }
    Ok(())
}

fn is_xml_character(character: char) -> bool {
    matches!(character, '\t' | '\r' | '\n' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}
