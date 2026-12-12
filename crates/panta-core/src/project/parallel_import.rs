//! 并行 VTK 的来源快照与工程提交边界。

use super::indexed_import::PreparedIndexedImport;
use super::native_import::{NativeImportSource, read_source_snapshot, source_root};
use super::{DecodedXmlGrid, ImportFormat, ProjectError, import};
use panta_file_exchange::import::source_digest;
use panta_file_exchange::parser::parallel::{ParallelGrid, parse_parallel_index};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use yuki_platform::{ContainmentError, canonicalize_within};

const MAX_PIECE_SOURCE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_DECODED_PIECE_BYTES: usize = 512 * 1024 * 1024;

pub(super) struct ParallelSources {
    root: PathBuf,
    pieces: Vec<PieceSource>,
}

struct PieceSource {
    reference: String,
    canonical: PathBuf,
    digest: String,
}

impl NativeImportSource {
    /// 按索引声明顺序预检并解码分块，准备可原子提交的单一索引网格。
    ///
    /// 解码回调在当前块完成前独占调用，并收到剩余的 Rust 输出载荷预算。VTK 适配器可在同一
    /// reader 的元数据读取后、数组解码前拒绝必需输出下界超限的块；预算不表示进程峰值。
    ///
    /// # Errors
    ///
    /// 引用缺失、越出索引目录树、数据冲突、超出资源上限或导入取消时返回诊断。
    pub fn prepare_parallel(
        self,
        mut decode: impl FnMut(ImportFormat, &[u8], usize) -> Result<DecodedXmlGrid, ProjectError>,
    ) -> Result<PreparedIndexedImport, ProjectError> {
        let piece_format = match self.format() {
            ImportFormat::Pvtu => ImportFormat::Vtu,
            ImportFormat::Pvtp => ImportFormat::Vtp,
            _ => {
                return Err(ProjectError::ImportInvalidFile(
                    self.snapshot.path.display().to_string(),
                ));
            }
        };
        let format = self.format().id().to_ascii_uppercase();
        let root = source_root(&self.snapshot.path)?;
        let index = parse_parallel_index(self.bytes(), piece_format)
            .map_err(|error| ProjectError::ImportParseFailed(format!("{format}: {error}")))?;
        let cancellation = self.scope.cancellation();
        let cancelled = || cancellation.is_cancelled();
        let mut seen = HashSet::with_capacity(index.pieces.len());
        let mut pieces = Vec::with_capacity(index.pieces.len());
        let mut merged = ParallelGrid::new(index.ids);
        let mut source_bytes = 0;
        let mut decoded_bytes = 0_usize;
        for (order, reference) in index.pieces.into_iter().enumerate() {
            let context = |detail: &str| piece_context(order, &reference, detail);
            let parse_error = |detail: &str| ProjectError::ImportParseFailed(context(detail));
            if cancelled() {
                return Err(import::import_cancelled());
            }
            let canonical = resolve_piece(&root, &reference, order)?;
            if !seen.insert(canonical.clone()) {
                return Err(parse_error("piece source is referenced more than once"));
            }
            let snapshot = match read_source_snapshot(&canonical, cancelled) {
                Ok(snapshot) => snapshot,
                Err(error) if cancelled() => return Err(error),
                Err(error) => return Err(parse_error(&error.detail())),
            };
            if snapshot.format() != piece_format {
                return Err(parse_error(
                    "piece target does not match the declared file type",
                ));
            }
            source_bytes += snapshot.bytes.len() as u64;
            if source_bytes > MAX_PIECE_SOURCE_BYTES {
                return Err(parse_error(
                    "total piece source bytes exceed the parallel VTK limit",
                ));
            }
            if resolve_piece(&root, &reference, order)? != canonical {
                return Err(ProjectError::ImportSourceChanged(context(
                    "piece changed while being read",
                )));
            }
            let remaining_bytes = MAX_DECODED_PIECE_BYTES.saturating_sub(decoded_bytes);
            let decoded = decode(piece_format, &snapshot.bytes, remaining_bytes)
                .map_err(|error| parse_error(&error.detail()))?;
            decoded_bytes = decoded_bytes.saturating_add(piece_payload_bytes(&decoded));
            if decoded_bytes > MAX_DECODED_PIECE_BYTES {
                return Err(parse_error(
                    "decoded pieces exceed the parallel VTK memory limit",
                ));
            }
            if piece_format == ImportFormat::Vtp
                && decoded
                    .dataset
                    .topology
                    .cells
                    .iter()
                    .any(|cell| matches!(cell, panta_mesh::IndexedCell::Tetrahedron(_)))
            {
                return Err(parse_error("VTP supports triangle polygons only"));
            }
            merged
                .append(decoded)
                .map_err(|error| parse_error(&error))?;
            pieces.push(PieceSource {
                reference,
                canonical,
                digest: source_digest(&snapshot.bytes),
            });
        }
        let data = merged.finish().map_err(ProjectError::ImportParseFailed)?;
        let mut prepared = self.prepare_xml_grid(data)?;
        prepared.parallel = Some(ParallelSources { root, pieces });
        Ok(prepared)
    }
}

impl ParallelSources {
    pub(super) fn verify(
        &self,
        index: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), ProjectError> {
        if source_root(index).ok().as_ref() != Some(&self.root) {
            return Err(ProjectError::ImportSourceChanged(
                index.display().to_string(),
            ));
        }
        for (order, piece) in self.pieces.iter().enumerate() {
            let changed = || {
                ProjectError::ImportSourceChanged(piece_context(
                    order,
                    &piece.reference,
                    "piece changed after the preview",
                ))
            };
            let resolve = || resolve_piece(&self.root, &piece.reference, order);
            if cancelled() {
                return Err(import::import_cancelled());
            }
            if resolve().ok().as_ref() != Some(&piece.canonical) {
                return Err(changed());
            }
            let snapshot = match read_source_snapshot(&piece.canonical, &cancelled) {
                Ok(snapshot) => snapshot,
                Err(error) if cancelled() => return Err(error),
                Err(_) => return Err(changed()),
            };
            if source_digest(&snapshot.bytes) != piece.digest
                || resolve().ok().as_ref() != Some(&piece.canonical)
            {
                return Err(changed());
            }
        }
        Ok(())
    }
}

fn resolve_piece(root: &Path, reference: &str, index: usize) -> Result<PathBuf, ProjectError> {
    canonicalize_within(root, &root.join(reference)).map_err(|error| match error {
        ContainmentError::Io(error) => {
            ProjectError::ImportFileMissing(piece_context(index, reference, &error.to_string()))
        }
        ContainmentError::NotContained(_) => ProjectError::ImportInvalidFile(piece_context(
            index,
            reference,
            "piece resolves outside the parallel VTK directory",
        )),
    })
}

fn piece_context(index: usize, reference: &str, detail: &str) -> String {
    format!("Parallel VTK piece {} ({reference}): {detail}", index + 1)
}

fn piece_payload_bytes(piece: &DecodedXmlGrid) -> usize {
    let data = &piece.dataset;
    data.fields.iter().chain(&data.topology.labels).fold(
        size_of_val(data.topology.points.as_slice())
            .saturating_add(size_of_val(data.topology.cells.as_slice())),
        |bytes, field| {
            bytes
                .saturating_add(size_of_val(field.values.as_slice()))
                .saturating_add(size_of::<panta_mesh::ScalarField>())
                .saturating_add(field.name.len())
                .saturating_add(field.units.len())
        },
    )
}

#[cfg(test)]
mod tests;
