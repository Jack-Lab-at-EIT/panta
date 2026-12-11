//! 工程导入记录、来源快照与格式分派。STEP 与 VTU 的解码由原生适配器执行。

use crate::parser::geometry::GeometryLayer;
use crate::parser::{self, grid::GridDataset, stl::StlError, vtu::MAX_SOURCE_BYTES};
use panta_mesh::{SurfaceMesh, SurfaceSummary};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::{Display, Formatter};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub mod stl;

pub use crate::parser::pvd::{Frame as PvdFrame, parse_pvd_index};

#[derive(Debug)]
pub enum ImportError {
    Missing(String),
    UnsupportedFormat(String),
    Read(String),
    Parse(StlError),
    Decode(String),
    SourceChanged(String),
    UnsupportedUnits(String),
    CoordinateOverflow,
}

impl Display for ImportError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ImportError {}

pub const IMPORT_RECORD_VERSION: u32 = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportRecord {
    pub record_version: u32,
    pub parser_version: u32,
    pub id: String,
    pub display_name: String,
    pub source_name: String,
    pub source_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_digest: Option<String>,
    pub source_size_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_modified_unix_ms: Option<u64>,
    pub mesh_asset_id: String,
    pub format: String,
    pub mesh_type: String,
    pub units: String,
    pub show_import_log: bool,
    pub triangle_count: u64,
    pub dimensions: [f64; 3],
    /// STEP 来源图层及显示三角面范围；旧工程和其他格式为空。
    #[serde(default, skip_serializing_if = "<[GeometryLayer]>::is_empty")]
    pub geometry_layers: Arc<[GeometryLayer]>,
}

/// 返回与来源名称分离的默认资产名；只移除该记录所声明格式的扩展名。
pub fn default_display_name(source_name: &str, format: &str) -> String {
    let extension = format.trim_prefix('.');
    source_name
        .rsplit_once('.')
        .filter(|(_, suffix)| suffix.eq_ignore_ascii_case(extension))
        .map_or_else(|| source_name.to_owned(), |(stem, _)| stem.to_owned())
}

pub struct SourceSnapshot {
    pub path: PathBuf,
    pub source_name: String,
    format: ImportFormat,
    pub bytes: Vec<u8>,
    pub modified_unix_ms: Option<u64>,
}

impl SourceSnapshot {
    pub fn format(&self) -> ImportFormat {
        self.format
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Stl,
    Vtu,
    Vtp,
    Vtk,
    Pvd,
    Pvtu,
    Pvtp,
    Step,
    Iges,
}

/// 对话框文案和后缀识别共用的格式表。`label` 进入稳定英文源；`suffixes` 为小写。
struct ImportFileKind {
    label: &'static str,
    suffixes: &'static [&'static str],
    format: ImportFormat,
}

const IMPORT_FILE_KINDS: &[ImportFileKind] = &[
    ImportFileKind {
        label: "STEP",
        suffixes: &["step", "stp"],
        format: ImportFormat::Step,
    },
    ImportFileKind {
        label: "IGES",
        suffixes: &["iges", "igs"],
        format: ImportFormat::Iges,
    },
    ImportFileKind {
        label: "STL",
        suffixes: &["stl"],
        format: ImportFormat::Stl,
    },
    ImportFileKind {
        label: "VTU",
        suffixes: &["vtu"],
        format: ImportFormat::Vtu,
    },
    ImportFileKind {
        label: "VTP",
        suffixes: &["vtp"],
        format: ImportFormat::Vtp,
    },
    ImportFileKind {
        label: "VTK",
        suffixes: &["vtk"],
        format: ImportFormat::Vtk,
    },
    ImportFileKind {
        label: "PVD",
        suffixes: &["pvd"],
        format: ImportFormat::Pvd,
    },
    ImportFileKind {
        label: "PVTU",
        suffixes: &["pvtu"],
        format: ImportFormat::Pvtu,
    },
    ImportFileKind {
        label: "PVTP",
        suffixes: &["pvtp"],
        format: ImportFormat::Pvtp,
    },
];

/// 按对话框顺序展开的小写后缀。同一格式的别名相邻。
pub fn import_file_suffixes() -> Vec<&'static str> {
    IMPORT_FILE_KINDS
        .iter()
        .flat_map(|kind| kind.suffixes.iter().copied())
        .collect()
}

fn join_import_labels(conjunction: &str) -> String {
    let mut labels = IMPORT_FILE_KINDS.iter().map(|kind| kind.label);
    let Some(first) = labels.next() else {
        return String::new();
    };
    let mut text = first.to_owned();
    let rest: Vec<&str> = labels.collect();
    if let Some((last, leading)) = rest.split_last() {
        for label in leading {
            text.push_str(", ");
            text.push_str(label);
        }
        text.push_str(", ");
        text.push_str(conjunction);
        text.push(' ');
        text.push_str(last);
    }
    text
}

/// 文件对话框过滤项的英文源，不含 Qt glob。
pub fn import_dialog_filter_source() -> String {
    format!("{} files", join_import_labels("and"))
}

/// 路径占位符的英文源，不含句号。
pub fn import_file_placeholder_source() -> String {
    format!("Choose a {} file", join_import_labels("or"))
}

/// `project.import_invalid_file` 的英文源。
pub fn import_invalid_file_source() -> String {
    format!("{}.", import_file_placeholder_source())
}

/// Qt 文件对话框使用的 glob。先全部小写，再按同一顺序做 ASCII 大写。
pub fn import_file_globs() -> String {
    let suffixes = import_file_suffixes();
    let mut globs = Vec::with_capacity(suffixes.len() * 2);
    for suffix in &suffixes {
        globs.push(format!("*.{suffix}"));
    }
    for suffix in &suffixes {
        globs.push(format!("*.{}", suffix.to_ascii_uppercase()));
    }
    globs.join(" ")
}

impl ImportFormat {
    pub fn id(self) -> &'static str {
        match self {
            Self::Stl => "stl",
            Self::Vtu => "vtu",
            Self::Vtp => "vtp",
            Self::Vtk => "vtk",
            Self::Pvd => "pvd",
            Self::Pvtu => "pvtu",
            Self::Pvtp => "pvtp",
            Self::Step => "step",
            Self::Iges => "iges",
        }
    }

    pub fn is_geometry_id(id: &str) -> bool {
        [Self::Step, Self::Iges]
            .into_iter()
            .any(|format| format.id() == id)
    }

    pub fn detect(path: &Path) -> Result<ImportFormat, ImportError> {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        IMPORT_FILE_KINDS
            .iter()
            .find_map(|kind| {
                kind.suffixes
                    .iter()
                    .any(|suffix| extension.eq_ignore_ascii_case(suffix))
                    .then_some(kind.format)
            })
            .ok_or_else(|| ImportError::UnsupportedFormat(path.display().to_string()))
    }
}

/// STL 使用来源字节。原生格式交接解码后的数据，由 Rust 复核。
pub enum ImportInput<'a> {
    Stl,
    Geometry(&'a parser::geometry::GeometryImportInput),
    XmlGrid(&'a GridDataset),
    Vtk,
}

pub enum ParsedImport {
    Stl(SurfaceMesh),
    Native(SurfaceSummary),
    Vtk(GridDataset, SurfaceSummary),
}

/// 按来源的格式解析，不接受与来源不匹配的输入。
pub fn parse(source: &SourceSnapshot, input: ImportInput<'_>) -> Result<ParsedImport, ImportError> {
    match (source.format, input) {
        (ImportFormat::Stl, ImportInput::Stl) => parser::stl::parse_stl(&source.bytes)
            .map(ParsedImport::Stl)
            .map_err(ImportError::Parse),
        (format @ (ImportFormat::Step | ImportFormat::Iges), ImportInput::Geometry(data)) => {
            parser::geometry::validate(data, format)
                .map(ParsedImport::Native)
                .map_err(ImportError::Decode)
        }
        (
            format @ (ImportFormat::Vtu
            | ImportFormat::Vtp
            | ImportFormat::Pvtu
            | ImportFormat::Pvtp),
            ImportInput::XmlGrid(data),
        ) => {
            if matches!(format, ImportFormat::Vtp | ImportFormat::Pvtp)
                && data
                    .topology
                    .cells
                    .iter()
                    .any(|cell| matches!(cell, panta_mesh::IndexedCell::Tetrahedron(_)))
            {
                return Err(ImportError::Decode(
                    "VTP supports triangle polygons only".to_owned(),
                ));
            }
            parser::grid::validate(data)
                .map(ParsedImport::Native)
                .map_err(ImportError::Decode)
        }
        (ImportFormat::Vtk, ImportInput::Vtk) => {
            let dataset = parser::vtk::read(&source.bytes).map_err(ImportError::Decode)?;
            let summary = parser::grid::validate(&dataset).map_err(ImportError::Decode)?;
            Ok(ParsedImport::Vtk(dataset, summary))
        }
        _ => Err(ImportError::UnsupportedFormat(
            source.path.display().to_string(),
        )),
    }
}

/// 为导入来源计算稳定的 SHA-256 快照标识。
pub fn source_digest(bytes: &[u8]) -> String {
    panta_mesh::format_asset_digest(Sha256::digest(bytes).as_ref())
}

/// 异步激活（073）使用的可取消读取错误：取消与读失败分开表达，
/// 不混入共享的 [`ImportError`]。
#[derive(Debug)]
pub enum CheckedReadError {
    Cancelled(String),
    Failed(ImportError),
}

impl Display for CheckedReadError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for CheckedReadError {}

/// 每个读取块（256 KiB）后查询一次取消检查点。
const READ_CHUNK_BYTES: usize = 256 * 1024;

/// 分块读取已登记扩展名的来源。VTU 在分配前和读取时检查大小上限。
pub fn read_source_checked(
    path: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<SourceSnapshot, CheckedReadError> {
    require_file(path)?;
    let format = ImportFormat::detect(path).map_err(CheckedReadError::Failed)?;
    read_snapshot(path, format, is_cancelled)
}

/// 读取后台网格或几何导入的来源，在分配缓冲前核对格式和大小上限。
pub fn read_native_source_checked(
    path: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<SourceSnapshot, CheckedReadError> {
    let format = ImportFormat::detect(path).map_err(CheckedReadError::Failed)?;
    if !matches!(
        format,
        ImportFormat::Step
            | ImportFormat::Iges
            | ImportFormat::Vtu
            | ImportFormat::Vtp
            | ImportFormat::Vtk
            | ImportFormat::Pvd
            | ImportFormat::Pvtu
            | ImportFormat::Pvtp
    ) {
        return Err(CheckedReadError::Failed(ImportError::UnsupportedFormat(
            path.display().to_string(),
        )));
    }
    if is_cancelled() {
        return Err(CheckedReadError::Cancelled(path.display().to_string()));
    }
    require_file(path)?;
    read_snapshot(path, format, is_cancelled)
}

/// 用固定大小的读取缓冲逐字节复核来源，成功时返回所打开文件的修改时间。
///
/// # Errors
///
/// 读取失败、来源内容或长度变化、分块读取前收到取消时返回对应诊断。
pub fn verify_source_unchanged(
    path: &Path,
    mut expected: &[u8],
    is_cancelled: impl Fn() -> bool,
) -> Result<Option<u64>, CheckedReadError> {
    require_file(path)?;
    let (mut file, metadata) = open_source(path)?;
    let mut chunk = vec![0; READ_CHUNK_BYTES];
    loop {
        let count = read_chunk(path, &mut file, &mut chunk, &is_cancelled)?;
        if count == 0 && expected.is_empty() {
            return Ok(modified_unix_ms(&metadata));
        }
        if count == 0 || !expected.starts_with(&chunk[..count]) {
            return Err(CheckedReadError::Failed(ImportError::SourceChanged(
                path.display().to_string(),
            )));
        }
        expected = &expected[count..];
    }
}

fn require_file(path: &Path) -> Result<(), CheckedReadError> {
    if !path.is_absolute() || !path.is_file() {
        return Err(CheckedReadError::Failed(ImportError::Missing(
            path.display().to_string(),
        )));
    }
    Ok(())
}

fn read_snapshot(
    path: &Path,
    format: ImportFormat,
    is_cancelled: impl Fn() -> bool,
) -> Result<SourceSnapshot, CheckedReadError> {
    let source_name = source_name(path).map_err(CheckedReadError::Failed)?;
    let (mut file, metadata) = open_source(path)?;
    let max_bytes = match format {
        ImportFormat::Vtu | ImportFormat::Vtp | ImportFormat::Vtk => Some(MAX_SOURCE_BYTES),
        ImportFormat::Pvd | ImportFormat::Pvtu | ImportFormat::Pvtp => {
            Some(crate::parser::xml_index::MAX_INDEX_BYTES)
        }
        ImportFormat::Stl | ImportFormat::Step | ImportFormat::Iges => None,
    };
    let bytes = read_snapshot_bytes(path, &mut file, metadata.len(), max_bytes, is_cancelled)?;
    Ok(SourceSnapshot {
        path: path.to_path_buf(),
        source_name,
        format,
        bytes,
        modified_unix_ms: modified_unix_ms(&metadata),
    })
}

fn read_snapshot_bytes(
    path: &Path,
    file: &mut impl Read,
    expected: u64,
    max_bytes: Option<u64>,
    is_cancelled: impl Fn() -> bool,
) -> Result<Vec<u8>, CheckedReadError> {
    check_size(expected, max_bytes)?;
    let mut bytes = Vec::new();
    reserve_source_bytes(
        path,
        &mut bytes,
        usize::try_from(expected).unwrap_or(usize::MAX),
    )?;
    let mut chunk = vec![0u8; READ_CHUNK_BYTES];
    loop {
        let read = read_chunk(path, file, &mut chunk, &is_cancelled)?;
        if read == 0 {
            break;
        }
        check_size(bytes.len() as u64 + read as u64, max_bytes)?;
        bytes.extend_from_slice(&chunk[..read]);
    }
    Ok(bytes)
}

fn open_source(path: &Path) -> Result<(fs::File, fs::Metadata), CheckedReadError> {
    let file = fs::File::open(path).map_err(|error| read_error(path, error))?;
    let metadata = file.metadata().map_err(|error| read_error(path, error))?;
    Ok((file, metadata))
}

fn read_chunk(
    path: &Path,
    file: &mut impl Read,
    buffer: &mut [u8],
    is_cancelled: &impl Fn() -> bool,
) -> Result<usize, CheckedReadError> {
    if is_cancelled() {
        return Err(CheckedReadError::Cancelled(path.display().to_string()));
    }
    file.read(buffer).map_err(|error| read_error(path, error))
}

fn modified_unix_ms(metadata: &fs::Metadata) -> Option<u64> {
    metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
}

fn check_size(bytes: u64, max_bytes: Option<u64>) -> Result<(), CheckedReadError> {
    if max_bytes.is_some_and(|limit| bytes > limit) {
        return Err(CheckedReadError::Failed(ImportError::Decode(
            "Grid source exceeds the import limit".to_owned(),
        )));
    }
    Ok(())
}

fn source_name(path: &Path) -> Result<String, ImportError> {
    path.file_name()
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned())
        .ok_or_else(|| ImportError::UnsupportedFormat(path.display().to_string()))
}

fn read_error(path: &Path, error: std::io::Error) -> CheckedReadError {
    CheckedReadError::Failed(ImportError::Read(format!("{}: {error}", path.display())))
}

fn reserve_source_bytes(
    path: &Path,
    bytes: &mut Vec<u8>,
    capacity: usize,
) -> Result<(), CheckedReadError> {
    match bytes.try_reserve_exact(capacity) {
        Ok(()) => Ok(()),
        Err(error) => Err(CheckedReadError::Failed(ImportError::Read(format!(
            "{}: allocation failed: {error}",
            path.display()
        )))),
    }
}

#[cfg(test)]
mod tests;
