//! 外部文件格式的解析器与共享数据契约。

pub mod geometry;
pub mod grid;
pub mod parallel;
pub(crate) mod pvd;
pub mod stl;
pub mod vtk;
pub mod vtu;
pub(crate) mod xml_index;
