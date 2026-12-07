use super::*;
use crate::export::{NativeEncoder, Output, VtkOutput};
use std::io;

const TETRA: &str = "# vtk DataFile Version 4.2
Tetrahedron
ASCII
DATASET UNSTRUCTURED_GRID
FIELD FieldData 2
panta_mm_per_unit 1 1 double
10
TimeValue 1 1 double
0.25
POINTS 4 double
0 0 0  1 0 0  0 2 0  0 0 3
CELLS 1 5
4 0 1 2 3
CELL_TYPES 1
10
POINT_DATA 4
SCALARS point%20value double
LOOKUP_TABLE default
1 2 3 4
METADATA
INFORMATION 1
NAME UNITS_LABEL LOCATION vtkDataArray
DATA kPa%20(gauge)

CELL_DATA 1
FIELD FieldData 2
region_id 1 1 unsigned_int
17
pressure 1 1 double
125
";

#[test]
fn reads_ascii_tetrahedra_with_both_legacy_connectivity_layouts() -> Result<(), String> {
    let newer = TETRA.replace("Version 4.2", "Version 5.1").replace(
        "CELLS 1 5\n4 0 1 2 3",
        "CELLS 2 4\nOFFSETS vtktypeint64\n0 4\nCONNECTIVITY vtktypeint64\n0 1 2 3",
    );
    for source in [TETRA, &newer] {
        let data = read(source.as_bytes())?;
        data.validate()?;
        assert_eq!(
            data.topology.cells,
            [IndexedCell::Tetrahedron([0, 1, 2, 3])]
        );
        assert_eq!(data.topology.labels[0].values, [Some(17.0)]);
        assert_eq!(data.fields[0].name, "point value");
        assert_eq!(data.fields[0].units, "kPa (gauge)");
        assert_eq!(data.fields[0].association, FieldAssociation::Point);
        assert_eq!(
            data.fields[0].values,
            [Some(1.0), Some(2.0), Some(3.0), Some(4.0)]
        );
        assert_eq!(data.fields[1].association, FieldAssociation::Cell);
        assert_eq!(data.fields[1].values, [Some(125.0)]);
        assert_eq!(data.millimetres_per_unit, Some(10.0));
        assert_eq!(data.time, Some(0.25));
    }
    Ok(())
}

#[test]
fn reads_polydata_triangle_and_leaves_unknown_coordinate_scale_for_confirmation()
-> Result<(), String> {
    let source = b"# vtk DataFile Version 4.2\nTriangle\nASCII\nDATASET POLYDATA\n\
                   POINTS 3 float\n0 0 0  1 1 0  0 1 0\nPOLYGONS 1 4\n3 0 1 2\n";
    let data = read(source)?;
    data.validate()?;
    assert_eq!(data.topology.cells, [IndexedCell::Triangle([0, 1, 2])]);
    assert_eq!(data.millimetres_per_unit, None);
    Ok(())
}

#[test]
fn reserved_name_is_a_label_only_for_cell_data() -> Result<(), String> {
    let source = TETRA.replace(
        "\nCELL_DATA 1",
        "\nSCALARS region_id double\nLOOKUP_TABLE default\n1.5 2 3 4\nCELL_DATA 1",
    );
    let data = read(source.as_bytes())?;
    data.validate()?;
    assert_eq!(data.topology.labels.len(), 1);
    assert_eq!(data.topology.labels[0].name, "region_id");
    assert_eq!(data.topology.labels[0].values, [Some(17.0)]);
    assert_eq!(data.fields[1].name, "region_id");
    assert_eq!(data.fields[1].association, FieldAssociation::Point);
    assert_eq!(data.fields[1].values[0], Some(1.5));
    Ok(())
}

#[test]
fn rejects_damaged_connectivity_unknown_types_and_tuple_mismatch() {
    for (from, to, detail) in [
        ("4 0 1 2 3\n", "3 0 1 2 3\n", "connectivity"),
        ("4 0 1 2 3\n", "4 0 1 2 9\n", "connectivity"),
        ("\n10\n", "\n12\n", "cell type"),
        ("POINT_DATA 4", "POINT_DATA 3", "tuple count"),
        (
            "pressure 1 1 double\n125",
            "pressure 1 2 double\n125 130",
            "tuple count",
        ),
    ] {
        let changed = TETRA.replace(from, to);
        let result = read(changed.as_bytes()).and_then(|data| data.validate());
        assert!(
            result.is_err_and(|message| message.contains(detail)),
            "{from} → {to}"
        );
    }
}

#[test]
fn rejects_duplicate_sections_and_wrong_field_association_count() -> Result<(), String> {
    let (geometry, attributes) = TETRA.split_once("POINT_DATA").ok_or("no point data")?;
    let (points, cells) = attributes.split_once("CELL_DATA").ok_or("no cell data")?;
    let duplicate = format!(
        "{geometry}CELL_DATA{cells}POINT_DATA{points}CELL_DATA 1\nSCALARS extra double\n2\n"
    );
    assert!(
        read(duplicate.as_bytes())
            .is_err_and(|detail| detail.contains("Duplicate Legacy VTK Cell"))
    );

    let bad_count = TETRA.replace(
        "CELL_DATA 1\nFIELD FieldData 2",
        "CELL_DATA 999\nFIELD FieldData 2",
    );
    assert!(read(bad_count.as_bytes()).is_err_and(|detail| detail.contains("Cell tuple count")));

    let repeated_polygons = b"# vtk DataFile Version 4.2\nTriangle\nASCII\nDATASET POLYDATA\n\
        POINTS 3 float\n0 0 0  1 1 0  0 1 0\nPOLYGONS 1 4\n3 0 1 2\nPOLYGONS 1 4\n3 0 2 1\n";
    assert!(read(repeated_polygons).is_err());
    Ok(())
}

struct RustOnly;

impl NativeEncoder for RustOnly {
    type Encoded = Vec<u8>;

    fn encode_step(&self, _: &[u8]) -> io::Result<Self::Encoded> {
        Err(io::Error::other("unexpected native STEP encoding"))
    }

    fn encode_fill_vtu(&self, _: &[u8], _: f64, _: u64) -> io::Result<Self::Encoded> {
        Err(io::Error::other("unexpected native VTU encoding"))
    }
}

#[test]
fn writes_binary_for_old_readers_and_rejects_wrapped_cell_type()
-> Result<(), Box<dyn std::error::Error>> {
    let mut dataset = read(TETRA.as_bytes())?;
    dataset.fields[0].units.clear();
    dataset.fields[0].name = "Temperature °C 50%".to_owned();
    dataset.fields[0].values[0] = None;
    let mut bytes = Vec::new();
    crate::export::write(
        &mut bytes,
        Output::Vtk(VtkOutput::Indexed(&dataset)),
        &RustOnly,
    )?;
    assert!(bytes.starts_with(b"# vtk DataFile Version 4.2\nPanta\nBINARY\n"));
    let reloaded = read(&bytes)?;
    assert_eq!(reloaded.topology, dataset.topology);
    assert_eq!(reloaded.fields, dataset.fields);
    assert_eq!(reloaded.millimetres_per_unit, dataset.millimetres_per_unit);
    assert_eq!(reloaded.time, dataset.time);

    let header = b"CELL_TYPES 1\n";
    let start = bytes
        .windows(header.len())
        .position(|slice| slice == header)
        .ok_or("missing CELL_TYPES")?
        + header.len();
    bytes[start..start + 4].copy_from_slice(&266_i32.to_be_bytes());
    assert!(read(&bytes).is_err_and(|error| error.contains("266")));
    Ok(())
}
