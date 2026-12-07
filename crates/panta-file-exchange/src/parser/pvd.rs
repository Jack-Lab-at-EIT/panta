//! 读取 ParaView PVD 固定网格结果序列索引。

use std::borrow::Cow;
use std::path::Path;

use quick_xml::events::{BytesDecl, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

/// 读取 UTF-8 PVD 集合，按文档顺序返回每个时间点的唯一 VTU 引用。
///
/// # Errors
///
/// 拒绝过大、空白或结构不受支持的索引、非递增的时间轴及不便携的帧路径。
pub fn parse_pvd_index(bytes: &[u8]) -> Result<Vec<Frame>, String> {
    check_index_size(bytes.len())?;
    let text = std::str::from_utf8(bytes).map_err(|error| format!("invalid PVD UTF-8: {error}"))?;
    if !text.chars().all(is_xml_character) {
        return Err("PVD contains an invalid XML character".to_owned());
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
            return Err("invalid PVD XML declaration".to_owned());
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
    if kind.as_deref() != Some("Collection") {
        return Err("PVD VTKFile type must be Collection".to_owned());
    }
    attributes(&expect_start(&mut reader, "Collection")?, [])?;

    let mut frames: Vec<Frame> = Vec::new();
    loop {
        match next_element_event(&mut reader)? {
            Event::Start(dataset) if dataset.name().as_ref() == b"DataSet" => {
                let frame_index = frames.len() + 1;
                let previous = frames.last().map(|frame| frame.time_s);
                let frame = parse_dataset(&dataset, previous)
                    .map_err(|error| format!("PVD DataSet {frame_index}: {error}"))?;
                expect_end(&mut reader, "DataSet")?;
                frames.push(frame);
            }
            Event::End(end) if end.name().as_ref() == b"Collection" => break,
            _ => {
                return Err(position_error(
                    &reader,
                    "expected a DataSet or </Collection>",
                ));
            }
        }
    }
    expect_end(&mut reader, "VTKFile")?;
    if !matches!(next_element_event(&mut reader)?, Event::Eof) {
        return Err(position_error(&reader, "expected the end of the PVD index"));
    }
    if frames.is_empty() {
        return Err("PVD Collection contains no DataSet".to_owned());
    }
    Ok(frames)
}

fn expect_start<'a>(reader: &mut Reader<&'a [u8]>, name: &str) -> Result<BytesStart<'a>, String> {
    match next_element_event(reader)? {
        Event::Start(element) if element.name().as_ref() == name.as_bytes() => Ok(element),
        _ => Err(position_error(reader, &format!("expected <{name}>"))),
    }
}

fn expect_end(reader: &mut Reader<&[u8]>, name: &str) -> Result<(), String> {
    match next_element_event(reader)? {
        Event::End(element) if element.name().as_ref() == name.as_bytes() => Ok(()),
        _ => Err(position_error(reader, &format!("expected </{name}>"))),
    }
}

fn next_element_event<'a>(reader: &mut Reader<&'a [u8]>) -> Result<Event<'a>, String> {
    loop {
        let event = reader
            .read_event()
            .map_err(|error| format!("PVD XML byte {}: {error}", reader.error_position()))?;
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

fn attributes<'a, const N: usize>(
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
        if attribute.value.contains(&b'<') {
            return Err("unescaped '<' in PVD attribute".to_owned());
        }
        let value = attribute
            .decoded_and_normalized_value(XmlVersion::Implicit1_0, element.decoder())
            .map_err(|error| error.to_string())?;
        if !value.chars().all(is_xml_character) {
            return Err("PVD attribute contains an invalid XML character".to_owned());
        }
        values[index] = Some(value);
    }
    Ok(values)
}

fn check_attribute_separator(element: &[u8], name: &[u8]) -> Result<(), String> {
    // quick-xml 的属性迭代器接受没有空白分隔的相邻属性。
    let separator = element
        .subslice_range(name)
        .and_then(|range| range.start.checked_sub(1))
        .and_then(|index| element.get(index).copied());
    if !separator.is_some_and(is_xml_whitespace) {
        return Err("PVD XML attributes must be separated by whitespace".to_owned());
    }
    Ok(())
}

fn parse_dataset(dataset: &BytesStart<'_>, previous: Option<f64>) -> Result<Frame, String> {
    let [time, file, group, part, _] =
        attributes(dataset, [b"timestep", b"file", b"group", b"part", b"name"])?;
    if group.is_some_and(|group| !group.is_empty())
        || part.is_some_and(|part| part.trim_ascii().parse::<u64>() != Ok(0))
    {
        return Err("only an empty group and part 0 are supported".to_owned());
    }
    let time = time.ok_or("missing timestep attribute")?;
    let frame = Frame {
        time_s: time
            .trim_ascii()
            .parse()
            .map_err(|_| format!("invalid timestep {time:?}"))?,
        file: file.ok_or("missing file attribute")?.into_owned(),
    };
    validate_frame(&frame, previous)?;
    Ok(frame)
}

fn is_xml_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

fn position_error(reader: &Reader<&[u8]>, message: &str) -> String {
    format!("PVD XML byte {}: {message}", reader.buffer_position())
}

/// PVD 索引的最大字节数，独立于引用的 VTU 文件大小。
pub(crate) const MAX_INDEX_BYTES: u64 = 16 * 1024 * 1024;

/// 单一时间点的 VTU 引用。
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// 物理时间（秒）。
    pub time_s: f64,
    /// 以 `/` 分隔的 UTF-8 路径，相对于索引所在目录。
    pub file: String,
}

pub(crate) fn validate_frame(frame: &Frame, previous: Option<f64>) -> Result<(), String> {
    if !frame.time_s.is_finite() {
        return Err("timestep must be finite".to_owned());
    }
    if previous.is_some_and(|time| frame.time_s <= time) {
        return Err(format!(
            "timestep {} must be strictly greater than the previous timestep",
            frame.time_s
        ));
    }
    if frame.file.chars().any(|character| {
        character.is_control()
            || !is_xml_character(character)
            || matches!(character, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
    }) || frame.file.split('/').any(|part| {
        part != "." && (part.is_empty() || part.ends_with(['.', ' ']) || windows_device_name(part))
    }) || !frame
        .file
        .rsplit('/')
        .next()
        .and_then(|component| Path::new(component).extension())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("vtu"))
    {
        return Err("file must be a portable relative .vtu path".to_owned());
    }
    Ok(())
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

pub(crate) fn is_xml_character(character: char) -> bool {
    matches!(character, '\t' | '\r' | '\n' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}

pub(crate) fn check_index_size(bytes: usize) -> Result<(), String> {
    if bytes as u64 > MAX_INDEX_BYTES {
        return Err(format!("PVD index exceeds {MAX_INDEX_BYTES} bytes"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection(datasets: &str) -> String {
        format!("<VTKFile type='Collection'><Collection>{datasets}</Collection></VTKFile>")
    }

    #[test]
    fn accepts_ordered_vtu_files_and_optional_paraview_metadata() -> Result<(), String> {
        let text = "\u{feff}<?xml version='1.0' encoding='utf-8' standalone='yes'?>\n\
            <!-- result frames -->\n\
            <VTKFile type='Collection' version='0.1' byte_order='LittleEndian'>\n\
              <Collection>\n\
                <DataSet timestep='-1e-3' file='./帧/phase &amp; stage&apos;s.VTU'/>\n\
                <DataSet timestep='0.125' group='' part='0' name='Fill' file='next.vtu'></DataSet>\n\
              </Collection>\n\
            </VTKFile>\n<!-- end -->";
        assert_eq!(
            parse_pvd_index(text.as_bytes())?,
            [
                Frame {
                    time_s: -0.001,
                    file: "./帧/phase & stage's.VTU".to_owned(),
                },
                Frame {
                    time_s: 0.125,
                    file: "next.vtu".to_owned()
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn rejects_wrong_structure_and_malformed_xml() {
        let text = collection("<DataSet timestep='1' file='frame.vtu'/>");
        for invalid in [
            String::new(),
            collection(""),
            text.replace("type='Collection'", "type='UnstructuredGrid'"),
            text.replace("<Collection>", "<Collection/><Collection>"),
            text.replace("<Collection>", "<Collection namespace='wrong'>"),
            text.replace("<Collection>", "<AppendedData><Collection>"),
            text.replace("<Collection>", "<Collection>text"),
            text.replace("<Collection>", "<Collection><![CDATA[text]]>"),
            text.replace("<Collection>", "<Collection><?unexpected processing?>"),
            text.replace("<Collection>", "<Collection><!-- malformed--->"),
            text.replace("<Collection>", ""),
            text.replace("</VTKFile>", ""),
            text.replace("frame.vtu", "frame&unknown;.vtu"),
            text.replace("frame.vtu", "frame&#xFFFE;.vtu"),
            text.replace("frame.vtu", "frame<bad.vtu"),
            text.replace("timestep='1' file", "timestep='1'file"),
            text.replace("timestep='1'", "timestep='1' timestep='2'"),
            text.replace("timestep='1'", "timestep=1"),
            text.replace("timestep='1'", ""),
            text.replace("file='frame.vtu'", ""),
            text.replace("<DataSet", "<dataset"),
            text.replace("frame.vtu'/>", "frame.vtu'><DataSet/></DataSet>"),
            format!("{text}{text}"),
            format!("<!DOCTYPE VTKFile [<!ENTITY frame 'a.vtu'>]>{text}"),
            format!("<?xml version='1.0' encoding='UTF-16'?>{text}"),
            format!("<?xml version='1.0' mystery='value'?>{text}"),
            format!("<!-- comment --><?xml version='1.0'?>{text}"),
            format!("\u{feff}\u{feff}{text}"),
        ] {
            assert!(
                parse_pvd_index(invalid.as_bytes()).is_err(),
                "accepted {invalid:?}"
            );
        }
        assert!(parse_pvd_index(b"\xff<VTKFile/>").is_err());
    }

    #[test]
    fn rejects_unsupported_times_groups_and_parts() {
        for (datasets, reason) in [
            ("<DataSet timestep='nan' file='a.vtu'/>", "finite"),
            ("<DataSet timestep='-inf' file='a.vtu'/>", "finite"),
            ("<DataSet timestep='1e999' file='a.vtu'/>", "finite"),
            ("<DataSet timestep='today' file='a.vtu'/>", "timestep"),
            ("<DataSet timestep='1' file='a.vtu' group='fill'/>", "group"),
            ("<DataSet timestep='1' file='a.vtu' part='1'/>", "part 0"),
            ("<DataSet timestep='1' file='a.vtu' part='NaN'/>", "part 0"),
            (
                "<DataSet timestep='-0' file='a.vtu'/><DataSet timestep='0' file='b.vtu'/>",
                "strictly",
            ),
            (
                "<DataSet timestep='2' file='a.vtu'/><DataSet timestep='1' file='b.vtu'/>",
                "strictly",
            ),
        ] {
            let result = parse_pvd_index(collection(datasets).as_bytes());
            assert!(
                matches!(result, Err(message) if message.contains("DataSet") && message.contains(reason))
            );
        }
    }

    #[test]
    fn rejects_path_components_that_do_not_travel_with_the_collection() {
        for file in [
            "",
            "/a.vtu",
            "//server/a.vtu",
            "C:/a.vtu",
            "C:a.vtu",
            r"dir\a.vtu",
            "dir/a.vtu:stream",
            "../a.vtu",
            "dir/../a.vtu",
            "dir/&#x2e;&#46;/a.vtu",
            "dir//a.vtu",
            "a.vtu/",
            "a.vtu/.",
            "dir./a.vtu",
            "dir /a.vtu",
            "a.vtu ",
            "NUL.vtu",
            "LPT¹/a.vtu",
            "COM1 .data/a.vtu",
            "a&#xdd;.pvtu",
            "a&#9;.vtu",
            "a&gt;b.vtu",
            "a&lt;b.vtu",
            "a&quot;b.vtu",
            "a|b.vtu",
            "a?b.vtu",
            "a*b.vtu",
        ] {
            let datasets = format!("<DataSet timestep='0' file='{file}'/>");
            let result = parse_pvd_index(collection(&datasets).as_bytes());
            assert!(
                matches!(result, Err(message) if message.contains("DataSet 1") && message.contains("portable")),
                "accepted or misdiagnosed {file:?}"
            );
        }
    }

    #[test]
    fn rejects_oversized_index_before_xml_parsing() {
        let oversized = vec![0xff; MAX_INDEX_BYTES as usize + 1];
        assert!(
            matches!(parse_pvd_index(&oversized), Err(message) if message.contains("index exceeds"))
        );
    }
}
