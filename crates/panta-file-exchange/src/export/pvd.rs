//! 写出 ParaView PVD 固定网格结果序列索引。

use std::io::{self, Write};

use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, Event};

use crate::parser::pvd::{Frame, validate_frame};
use crate::parser::xml_index::check_index_size;

/// 写入 ParaView PVD 索引，保留时间顺序并转义 VTU 路径的 XML 属性值。
///
/// # Errors
///
/// 无效帧或过大的索引返回 `InvalidInput`。目标 writer 的写入错误原样返回。
pub fn write_pvd_index(writer: &mut impl Write, frames: &[Frame]) -> io::Result<()> {
    if frames.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "PVD Collection contains no DataSet",
        ));
    }
    let mut xml = Writer::new_with_indent(Vec::new(), b' ', 2);
    xml.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))?;
    let mut vtk_file = BytesStart::new("VTKFile");
    vtk_file.push_attribute(("type", "Collection"));
    vtk_file.push_attribute(("version", "0.1"));
    xml.write_event(Event::Start(vtk_file))?;
    xml.write_event(Event::Start(BytesStart::new("Collection")))?;

    let mut previous = None;
    for (index, frame) in frames.iter().enumerate() {
        check_index_size(frame.file.len()).map_err(invalid_input)?;
        validate_frame(frame, previous).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("PVD DataSet {}: {error}", index + 1),
            )
        })?;
        let mut dataset = BytesStart::new("DataSet");
        let time = frame.time_s.to_string();
        dataset.push_attribute(("timestep", time.as_str()));
        dataset.push_attribute(("group", ""));
        dataset.push_attribute(("part", "0"));
        dataset.push_attribute(("file", frame.file.as_str()));
        xml.write_event(Event::Empty(dataset))?;
        check_index_size(xml.get_ref().len()).map_err(invalid_input)?;
        previous = Some(frame.time_s);
    }
    xml.write_event(Event::End(BytesEnd::new("Collection")))?;
    xml.write_event(Event::End(BytesEnd::new("VTKFile")))?;
    let mut bytes = xml.into_inner();
    bytes.push(b'\n');
    check_index_size(bytes.len()).map_err(invalid_input)?;
    writer.write_all(&bytes)
}

fn invalid_input(error: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::pvd::parse_pvd_index;

    #[test]
    fn round_trip_preserves_times_and_escapes_paths() -> io::Result<()> {
        let frames = [
            Frame {
                time_s: 0.0,
                file: "帧/Fill & stage's.vtu".to_owned(),
            },
            Frame {
                time_s: 0.123_456_789_012_345_68,
                file: "帧/last.vtu".to_owned(),
            },
        ];
        let mut bytes = Vec::new();
        write_pvd_index(&mut bytes, &frames)?;
        let xml = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        assert!(xml.contains("group=\"\" part=\"0\" file=\"帧/Fill &amp; stage&apos;s.vtu\""));
        assert_eq!(parse_pvd_index(&bytes).map_err(io::Error::other)?, frames);
        Ok(())
    }

    #[test]
    fn rejects_invalid_frames_before_writing() {
        let frame = Frame {
            time_s: 1.0,
            file: "a.vtu".to_owned(),
        };
        for frames in [
            vec![],
            vec![frame.clone(), frame.clone()],
            vec![
                frame.clone(),
                Frame {
                    time_s: 2.0,
                    file: "../b.vtu".to_owned(),
                },
            ],
            vec![Frame {
                time_s: f64::INFINITY,
                ..frame.clone()
            }],
        ] {
            let mut bytes = Vec::new();
            assert!(
                matches!(write_pvd_index(&mut bytes, &frames), Err(error) if error.kind() == io::ErrorKind::InvalidInput)
            );
            assert!(bytes.is_empty());
        }
    }
}
