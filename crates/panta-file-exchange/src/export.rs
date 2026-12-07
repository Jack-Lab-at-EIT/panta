//! 将已验证的几何、网格与结果数据分派到相应的外部格式写出器。

mod pvd;
mod stl;
mod vtk;
mod vtu;

use crate::parser::grid::GridDataset;
pub use crate::parser::pvd::Frame as PvdFrame;
use panta_mesh::{SurfaceMesh, TetMesh, TetSection};
pub use pvd::write_pvd_index;
use std::io::{self, Write};
pub use vtu::VtuProvenance;

/// 已验证的导出输入。STEP 使用 B-rep，Fill 帧使用归档的 VTU 字节和来源元数据。
pub enum Output<'a> {
    Stl(&'a SurfaceMesh),
    Step(&'a [u8]),
    Vtu(VtuOutput<'a>),
    Vtk(VtkOutput<'a>),
    FillFrame {
        source: &'a [u8],
        time_s: f64,
        mesh_revision: u64,
    },
}

pub enum VtuOutput<'a> {
    Tetrahedral(&'a TetMesh, VtuProvenance<'a>),
    Section(&'a TetSection, VtuProvenance<'a>),
    Indexed(&'a GridDataset, u64),
}

/// Legacy VTK 写出的索引网格或已校验体网格，后者可附边界组到来源面的映射。
pub enum VtkOutput<'a> {
    Indexed(&'a GridDataset),
    Tetrahedral(&'a TetMesh, &'a [u32]),
}

/// 由调用方提供同步原生编码。结果拥有编码后的字节，输入只在调用期间借用。
pub trait NativeEncoder {
    type Encoded: AsRef<[u8]>;

    fn encode_step(&self, brep: &[u8]) -> io::Result<Self::Encoded>;

    fn encode_fill_vtu(
        &self,
        source: &[u8],
        time_s: f64,
        mesh_revision: u64,
    ) -> io::Result<Self::Encoded>;
}

/// 写入选定格式。调用方负责在工作线程调用、检查取消和原子发布。
pub fn write(
    writer: &mut impl Write,
    output: Output<'_>,
    encoder: &impl NativeEncoder,
) -> io::Result<()> {
    match output {
        Output::Stl(mesh) => stl::write(writer, mesh),
        Output::Step(brep) => write_converted(writer, encoder.encode_step(brep)?.as_ref()),
        Output::Vtu(vtu) => write_vtu(writer, vtu),
        Output::Vtk(vtk) => vtk::write(writer, vtk),
        Output::FillFrame {
            source,
            time_s,
            mesh_revision,
        } => write_converted(
            writer,
            encoder
                .encode_fill_vtu(source, time_s, mesh_revision)?
                .as_ref(),
        ),
    }
}

/// 直接写出 Rust 持有的 VTU 网格或字段，无需原生编码能力。
pub fn write_vtu(writer: &mut impl Write, output: VtuOutput<'_>) -> io::Result<()> {
    vtu::write(writer, output)
}

fn write_converted(writer: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file conversion produced no data",
        ));
    }
    for chunk in bytes.chunks(64 * 1024) {
        writer.write_all(chunk)?;
    }
    Ok(())
}
