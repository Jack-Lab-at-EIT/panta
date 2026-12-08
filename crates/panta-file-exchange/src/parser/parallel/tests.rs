use super::*;
use crate::parser::grid::{DecodedXmlGrid, GridDataset};
use panta_mesh::{FieldAssociation, IndexedCell, IndexedMesh, ScalarField};

#[test]
fn preserves_piece_order_and_accepts_vtk_writer_metadata() -> Result<(), String> {
    let bytes = br#"<VTKFile type="PUnstructuredGrid" version="1.0" byte_order="LittleEndian">
      <PUnstructuredGrid GhostLevel="1">
        <FieldData><DataArray type="Float64" Name="TimeValue" format="ascii">1.25
          <InformationKey name="UNITS_LABEL" location="vtkDataArray">s</InformationKey>
        </DataArray></FieldData>
        <PPointData GlobalIds="MeshIds" HigherOrderDegrees="Degrees">
          <PDataArray type="Int64" Name="MeshIds" IdType="1"/>
          <PArray type="String" Name="Names"/>
        </PPointData>
        <PPoints><PDataArray type="Float64" NumberOfComponents="3"/></PPoints>
        <Piece Source="./pieces/first &amp; one.VTU"/>
        <Piece Source="last.vtu"/>
      </PUnstructuredGrid>
    </VTKFile>"#;
    let index = parse_parallel_index(bytes, ImportFormat::Vtu)?;
    assert_eq!(index.pieces, ["./pieces/first & one.VTU", "last.vtu"]);
    assert_eq!(index.ids.point.as_deref(), Some("MeshIds"));
    assert_eq!(index.ids.cell, None);
    assert!(parse_parallel_index(bytes, ImportFormat::Vtp).is_err());
    let too_many = format!(
        "<VTKFile type='PPolyData'><PPolyData>{}</PPolyData></VTKFile>",
        "<Piece Source='grid.vtp'/>".repeat(MAX_PIECES + 1)
    );
    assert!(
        matches!(parse_parallel_index(too_many.as_bytes(), ImportFormat::Vtp),
        Err(error) if error.contains("exceeds"))
    );
    Ok(())
}

fn triangle(x: f64, ids: Option<[f64; 3]>, value: f64, ghost: f64) -> DecodedXmlGrid {
    let field = |name: &str, values: &[f64]| ScalarField {
        association: FieldAssociation::Point,
        values: values.iter().copied().map(Some).collect(),
        name: name.to_owned(),
        units: String::new(),
    };
    let mut fields = vec![
        field("Scalar", &[value, 301., 302.]),
        field("vtkGhostType", &[ghost, 0., 0.]),
    ];
    if let Some(ids) = ids {
        fields.push(field("GlobalNodeId", &ids));
    }
    DecodedXmlGrid {
        dataset: GridDataset {
            topology: IndexedMesh {
                points: vec![[x, 0., 0.], [x + 1., 0., 0.], [x, 1., 0.]],
                cells: vec![IndexedCell::Triangle([0, 1, 2])],
                labels: Vec::new(),
            },
            fields,
            skipped_arrays: Vec::new(),
            time: None,
            millimetres_per_unit: None,
        },
        point_id_array: None,
        cell_id_array: None,
        skipped_arrays: Vec::new(),
    }
}

#[test]
fn uses_owned_point_values_and_keeps_local_namespaces_without_ids() -> Result<(), String> {
    let mut grid = ParallelGrid::new(GlobalIdArrays::default());
    grid.append(triangle(0., Some([9., 10., 11.]), 999., 1.))?;
    grid.append(triangle(0., Some([9., 12., 13.]), 300., 0.))?;
    let grid = grid.finish()?;
    assert_eq!(
        grid.topology.cells,
        [
            IndexedCell::Triangle([0, 1, 2]),
            IndexedCell::Triangle([0, 3, 4])
        ]
    );
    assert_eq!(grid.fields[0].values[0], Some(300.));
    assert_eq!(grid.topology.points[1], grid.topology.points[3]);

    let mut local = ParallelGrid::new(GlobalIdArrays::default());
    local.append(triangle(0., None, 300., 0.))?;
    local.append(triangle(0., None, 900., 0.))?;
    assert_eq!(
        local.finish()?.topology.cells,
        [
            IndexedCell::Triangle([0, 1, 2]),
            IndexedCell::Triangle([3, 4, 5])
        ]
    );
    Ok(())
}

#[test]
fn rejects_ambiguous_overlap_or_field_schemas() -> Result<(), String> {
    for (mut second, detail) in [
        (
            triangle(1., Some([9., 12., 13.]), 300., 0.),
            "coordinates differ",
        ),
        (
            triangle(0., Some([9., 12., 13.]), 999., 0.),
            "field Scalar differs",
        ),
        (triangle(0., None, 300., 0.), "missing Point global ID"),
        (
            triangle(0., Some([9.5, 12., 13.]), 300., 0.),
            "invalid global ID",
        ),
        (triangle(0., Some([9., 12., 13.]), 300., 2.), "hidden point"),
        (
            triangle(0., Some([9., 12., 13.]), 300., 4.),
            "invalid Point vtkGhostType",
        ),
        (
            triangle(0., Some([9., 12., 13.]), 300., 0.),
            "different units",
        ),
    ] {
        let mut grid = ParallelGrid::new(GlobalIdArrays::default());
        grid.append(triangle(0., Some([9., 10., 11.]), 300., 0.))?;
        if detail == "different units" {
            second.dataset.fields[0].units = "K".to_owned();
        }
        assert!(
            matches!(grid.append(second), Err(error) if error.contains(detail)),
            "{detail}"
        );
    }
    Ok(())
}

#[test]
fn uses_the_owner_even_when_its_piece_only_has_ghost_cells() -> Result<(), String> {
    for ghost_first in [false, true] {
        let mut owner = triangle(0., Some([9., 10., 11.]), 300., 0.);
        owner.dataset.fields.push(ScalarField {
            association: FieldAssociation::Cell,
            name: "vtkGhostType".to_owned(),
            units: String::new(),
            values: vec![Some(1.)],
        });
        let ghost = triangle(0., Some([9., 12., 13.]), 999., 1.);
        let mut grid = ParallelGrid::new(GlobalIdArrays::default());
        let pieces = if ghost_first {
            [ghost, owner]
        } else {
            [owner, ghost]
        };
        for piece in pieces {
            grid.append(piece)?;
        }
        let grid = grid.finish()?;
        assert_eq!(grid.topology.points.len(), 3);
        assert_eq!(grid.topology.cells, [IndexedCell::Triangle([0, 1, 2])]);
        assert_eq!(grid.fields[0].values, [Some(300.), Some(301.), Some(302.)]);
        assert_eq!(grid.fields[1].values, [Some(9.), Some(12.), Some(13.)]);
    }
    Ok(())
}
