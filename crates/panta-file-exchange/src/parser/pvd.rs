//! 读取 ParaView PVD 固定网格结果序列索引。

use super::xml_index::{
    self, attributes, expect_end, expect_start, is_portable_reference, next_element_event,
    position_error,
};
use quick_xml::events::{BytesStart, Event};

/// 读取 UTF-8 PVD 集合，按文档顺序返回每个时间点的唯一 VTU 引用。
///
/// # Errors
///
/// 拒绝过大、空白或结构不受支持的索引、非递增的时间轴及不便携的帧路径。
pub fn parse_pvd_index(bytes: &[u8]) -> Result<Vec<Frame>, String> {
    let (mut reader, kind) = xml_index::open(bytes)?;
    if kind != "Collection" {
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
    if !is_portable_reference(&frame.file, "vtu") {
        return Err("file must be a portable relative .vtu path".to_owned());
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
        let oversized = vec![0xff; xml_index::MAX_INDEX_BYTES as usize + 1];
        assert!(
            matches!(parse_pvd_index(&oversized), Err(message) if message.contains("index exceeds"))
        );
    }
}
