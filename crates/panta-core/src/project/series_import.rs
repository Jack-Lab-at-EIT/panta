//! PVD 来源边界及固定网格逐帧校验。

use super::indexed_import::PreparedIndexedImport;
use super::native_import::{NativeImportSource, read_source_snapshot, source_root};
use super::{DecodedXmlGrid, GridDataset, ImportFormat, ProjectError, import};
use panta_file_exchange::import::{PvdFrame as Frame, parse_pvd_index, source_digest};
use panta_file_exchange::parser::grid::validate_surface_summary;
use panta_mesh::{FieldAssociation, IndexedMesh, ScalarField};
use std::path::{Path, PathBuf};
use yuki_platform::{ContainmentError, canonicalize_within};

mod spill;
use spill::{SeriesSpill, SpilledFrame};

pub(super) const MAX_PVD_FRAMES: usize = 4096;
const MAX_SERIES_SOURCE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_DECODED_SERIES_BYTES: usize = 512 * 1024 * 1024;
const SERIES_SPILL_THRESHOLD_BYTES: usize = 64 * 1024 * 1024;

pub(super) struct PreparedSeriesImport {
    root: PathBuf,
    first: FrameSource,
    next: Vec<PreparedFrame>,
    /// `prepare_commit` 完成全部来源复核后将所有权移交给发布载荷。
    spill: Option<SeriesSpill>,
}

struct FrameSource {
    entry: Frame,
    canonical: PathBuf,
    digest: String,
}

struct PreparedFrame {
    source: FrameSource,
    points: Option<Vec<[f64; 3]>>,
    millimetres_per_unit: Option<f64>,
    payload: PreparedFramePayload,
}

pub(super) struct PreparedSeriesPayload {
    memory: Option<Vec<Option<SeriesFramePayload>>>,
    /// 发布按帧读回；成功、取消或失败离开作用域时均由 Drop 删除。
    spill: Option<SeriesSpill>,
    frames: Vec<SpilledFrame>,
}

pub(super) struct SeriesFramePayload {
    pub(super) time_s: f64,
    pub(super) fields: Vec<ScalarField>,
    pub(super) skipped_arrays: Vec<String>,
}

enum PreparedFramePayload {
    Memory(SeriesFramePayload),
    Spilled(SpilledFrame),
}

impl PreparedSeriesPayload {
    pub(super) fn len(&self) -> usize {
        self.memory.as_ref().map_or(self.frames.len(), Vec::len)
    }

    pub(super) fn read_frame(
        &mut self,
        index: usize,
        check_cancel: impl FnMut() -> Result<(), ProjectError>,
    ) -> Result<SeriesFramePayload, ProjectError> {
        if let Some(memory) = &mut self.memory {
            return memory
                .get_mut(index)
                .and_then(Option::take)
                .ok_or_else(spill::invalid_spill);
        }
        let frame = self
            .frames
            .get(index)
            .copied()
            .ok_or_else(|| ProjectError::Io("unknown PVD staging frame".to_owned()))?;
        self.spill
            .as_mut()
            .ok_or_else(spill::invalid_spill)?
            .read(frame, check_cancel)
    }
}

impl NativeImportSource {
    /// 逐个读取 PVD 引用的 VTU，保留来源摘要及固定网格结果预览。
    ///
    /// # Errors
    ///
    /// 索引、引用路径、网格、编号或字段校验失败，超出序列资源上限，或取消时返回诊断。
    pub fn prepare_pvd(
        self,
        decode: impl FnMut(&[u8]) -> Result<DecodedXmlGrid, ProjectError>,
    ) -> Result<PreparedIndexedImport, ProjectError> {
        self.prepare_pvd_with_threshold(decode, SERIES_SPILL_THRESHOLD_BYTES)
    }

    fn prepare_pvd_with_threshold(
        self,
        mut decode: impl FnMut(&[u8]) -> Result<DecodedXmlGrid, ProjectError>,
        spill_threshold_bytes: usize,
    ) -> Result<PreparedIndexedImport, ProjectError> {
        if self.format() != ImportFormat::Pvd {
            return Err(ProjectError::ImportInvalidFile(
                self.snapshot.path.display().to_string(),
            ));
        }
        let cancellation = self.scope.cancellation();
        let cancelled = || cancellation.is_cancelled();
        let root = source_root(&self.snapshot.path)?;
        let entries = parse_pvd_index(self.bytes()).map_err(ProjectError::ImportParseFailed)?;
        if entries.len() > MAX_PVD_FRAMES {
            return Err(ProjectError::ImportParseFailed(format!(
                "PVD exceeds the limit of {MAX_PVD_FRAMES} frames"
            )));
        }
        let mut entries = entries.into_iter();
        let first_entry = entries
            .next()
            .ok_or_else(|| ProjectError::ImportParseFailed("PVD has no frames".to_owned()))?;
        let mut source_bytes = 0;
        let mut read = |entry| read_frame(&root, entry, &mut source_bytes, cancelled, &mut decode);
        let (first_source, first) = read(first_entry)?;
        let mut decoded_bytes = retained_bytes(&first.dataset, true, true);
        check_decoded_budget(decoded_bytes, &first_source)?;
        let summary = first
            .dataset
            .topology
            .surface_summary()
            .and_then(validate_surface_summary)
            .map_err(|error| first_source.parse_error(&error))?;
        let first_ids = frame_ids(&first_source, &first)?;
        let mut next: Vec<PreparedFrame> = Vec::with_capacity(entries.len());
        let mut spill = None;
        let mut spill_unavailable = false;
        for entry in entries {
            let (source, decoded) = read(entry)?;
            validate_fixed_topology(&first.dataset.topology, &decoded.dataset.topology, &source)?;
            let ids = frame_ids(&source, &decoded)?;
            if ids.0 != first_ids.0 || ids.1 != first_ids.1 {
                return Err(source.parse_error("point or cell numbering changed"));
            }
            // 若按各自来源比例归一化后相同，首帧坐标也代表该帧的物理网格。
            let keep_points = !share_coordinates(&first.dataset, &decoded.dataset, cancelled)?;
            decoded_bytes =
                decoded_bytes.saturating_add(retained_bytes(&decoded.dataset, false, keep_points));
            check_decoded_budget(decoded_bytes, &source)?;
            if spill.is_none() && !spill_unavailable && decoded_bytes >= spill_threshold_bytes {
                // 临时目录不可用时保留内存路径，避免改变原有合法输入的可用范围。
                if let Ok(mut staging) = SeriesSpill::new() {
                    for frame in &mut next {
                        if let PreparedFramePayload::Memory(payload) = &frame.payload {
                            let spilled = staging.append(
                                payload.time_s,
                                &payload.fields,
                                &payload.skipped_arrays,
                                cancelled,
                            )?;
                            frame.payload = PreparedFramePayload::Spilled(spilled);
                        }
                    }
                    spill = Some(staging);
                } else {
                    spill_unavailable = true;
                }
            }
            let payload = if let Some(staging) = &mut spill {
                PreparedFramePayload::Spilled(staging.append(
                    source.entry.time_s,
                    &decoded.dataset.fields,
                    &decoded.dataset.skipped_arrays,
                    cancelled,
                )?)
            } else {
                PreparedFramePayload::Memory(SeriesFramePayload {
                    time_s: source.entry.time_s,
                    fields: decoded.dataset.fields,
                    skipped_arrays: decoded.dataset.skipped_arrays,
                })
            };
            next.push(PreparedFrame {
                source,
                points: keep_points.then_some(decoded.dataset.topology.points),
                millimetres_per_unit: decoded.dataset.millimetres_per_unit,
                payload,
            });
        }
        Ok(PreparedIndexedImport {
            source: self,
            data: first.dataset,
            summary,
            parallel: None,
            series: Some(PreparedSeriesImport {
                root,
                first: first_source,
                next,
                spill,
            }),
        })
    }
}

impl PreparedSeriesImport {
    pub(super) fn requires_coordinate_scale(&self) -> bool {
        self.next
            .iter()
            .any(|frame| frame.millimetres_per_unit.is_none())
    }

    pub(super) fn prepare_commit(
        self,
        index_path: &Path,
        mesh: &IndexedMesh,
        requested_scale: Option<f64>,
        cancelled: impl Fn() -> bool,
    ) -> Result<PreparedSeriesPayload, ProjectError> {
        if source_root(index_path).ok().as_ref() != Some(&self.root) {
            return Err(ProjectError::ImportSourceChanged(
                index_path.display().to_string(),
            ));
        }
        self.first.verify(&self.root, &cancelled)?;
        let mut frames = Vec::with_capacity(self.next.len());
        let mut memory = self
            .spill
            .is_none()
            .then(|| Vec::with_capacity(self.next.len()));
        for frame in self.next {
            frame.source.verify(&self.root, &cancelled)?;
            frame.validate_coordinates(mesh, requested_scale, &cancelled)?;
            match frame.payload {
                PreparedFramePayload::Memory(payload) => memory
                    .as_mut()
                    .ok_or_else(spill::invalid_spill)?
                    .push(Some(payload)),
                PreparedFramePayload::Spilled(spilled) => frames.push(spilled),
            }
        }
        Ok(PreparedSeriesPayload {
            memory,
            spill: self.spill,
            frames,
        })
    }

    pub(super) fn first_units_error(&self, detail: &str) -> ProjectError {
        ProjectError::ImportUnsupportedUnits(self.first.context(detail))
    }
}

impl PreparedFrame {
    fn validate_coordinates(
        &self,
        mesh: &IndexedMesh,
        requested_scale: Option<f64>,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), ProjectError> {
        let scale = self
            .millimetres_per_unit
            .or(requested_scale)
            .filter(|&value| value.is_finite() && value > 0.0)
            .ok_or_else(|| {
                ProjectError::ImportUnsupportedUnits(
                    self.source
                        .context("Select a length unit for the grid coordinates"),
                )
            })?;
        let Some(points) = &self.points else {
            return if cancelled() {
                Err(import::import_cancelled())
            } else {
                Ok(())
            };
        };
        for (base, points) in mesh.points.chunks(4096).zip(points.chunks(4096)) {
            if cancelled() {
                return Err(import::import_cancelled());
            }
            for (reference, point) in base.iter().zip(points) {
                let scaled = point.map(|coordinate| coordinate * scale);
                if scaled.iter().any(|coordinate| !coordinate.is_finite()) {
                    return Err(ProjectError::ImportUnsupportedUnits(
                        self.source
                            .context("grid coordinates overflow in millimetres"),
                    ));
                }
                if scaled != *reference {
                    return Err(self
                        .source
                        .parse_error("ordered point coordinates differ from the first frame"));
                }
            }
        }
        Ok(())
    }
}

impl FrameSource {
    fn verify(&self, root: &Path, cancelled: impl Fn() -> bool) -> Result<(), ProjectError> {
        let changed =
            || ProjectError::ImportSourceChanged(self.context("frame changed after the preview"));
        if cancelled() {
            return Err(import::import_cancelled());
        }
        if resolve_frame(root, &self.entry).ok().as_ref() != Some(&self.canonical) {
            return Err(changed());
        }
        let snapshot = match read_source_snapshot(&self.canonical, &cancelled) {
            Ok(snapshot) => snapshot,
            Err(error) if cancelled() => return Err(error),
            Err(_) => return Err(changed()),
        };
        if snapshot.format() != ImportFormat::Vtu
            || source_digest(&snapshot.bytes) != self.digest
            || resolve_frame(root, &self.entry).ok().as_ref() != Some(&self.canonical)
        {
            return Err(changed());
        }
        Ok(())
    }

    fn context(&self, detail: &str) -> String {
        frame_context(&self.entry, detail)
    }

    fn parse_error(&self, detail: &str) -> ProjectError {
        ProjectError::ImportParseFailed(self.context(detail))
    }
}

fn read_frame(
    root: &Path,
    entry: Frame,
    source_bytes: &mut u64,
    cancelled: impl Fn() -> bool,
    decode: &mut impl FnMut(&[u8]) -> Result<DecodedXmlGrid, ProjectError>,
) -> Result<(FrameSource, DecodedXmlGrid), ProjectError> {
    if cancelled() {
        return Err(import::import_cancelled());
    }
    let target = resolve_frame(root, &entry)?;
    let snapshot = read_source_snapshot(&target, &cancelled)?;
    if snapshot.format() != ImportFormat::Vtu {
        return Err(ProjectError::ImportInvalidFile(frame_context(
            &entry,
            "target does not identify a VTU frame",
        )));
    }
    *source_bytes = source_bytes.saturating_add(snapshot.bytes.len() as u64);
    if *source_bytes > MAX_SERIES_SOURCE_BYTES {
        return Err(ProjectError::ImportParseFailed(frame_context(
            &entry,
            "total VTU source bytes exceed the PVD import limit",
        )));
    }
    if resolve_frame(root, &entry)? != target {
        return Err(ProjectError::ImportSourceChanged(frame_context(
            &entry,
            "frame changed while being read",
        )));
    }
    let source = FrameSource {
        entry,
        canonical: target,
        digest: source_digest(&snapshot.bytes),
    };
    let mut frame = decode(&snapshot.bytes).map_err(|error| source.parse_error(&error.detail()))?;
    if cancelled() {
        return Err(import::import_cancelled());
    }
    // 时间轴以 PVD 索引为准。
    frame.dataset.time = Some(source.entry.time_s);
    frame
        .dataset
        .validate()
        .map_err(|error| source.parse_error(&error))?;
    Ok((source, frame))
}

fn resolve_frame(root: &Path, entry: &Frame) -> Result<PathBuf, ProjectError> {
    let path = root.join(&entry.file);
    canonicalize_within(root, &path).map_err(|error| match error {
        ContainmentError::Io(error) => {
            ProjectError::ImportFileMissing(frame_context(entry, &error.to_string()))
        }
        ContainmentError::NotContained(_) => ProjectError::ImportInvalidFile(frame_context(
            entry,
            "frame resolves outside the PVD directory",
        )),
    })
}

fn frame_context(entry: &Frame, detail: &str) -> String {
    format!("PVD frame {} ({}): {detail}", entry.time_s, entry.file)
}

fn share_coordinates(
    first: &GridDataset,
    frame: &GridDataset,
    cancelled: impl Fn() -> bool,
) -> Result<bool, ProjectError> {
    let (Some(first_scale), Some(frame_scale)) =
        (first.millimetres_per_unit, frame.millimetres_per_unit)
    else {
        // 缺少来源比例时，预检阶段无法判断后续用户选择的单位。
        return Ok(false);
    };
    if !first_scale.is_finite()
        || first_scale <= 0.0
        || !frame_scale.is_finite()
        || frame_scale <= 0.0
    {
        return Ok(false);
    }
    // validate_fixed_topology 已核对两个点数组的长度。
    for (first_chunk, frame_chunk) in first
        .topology
        .points
        .chunks(4096)
        .zip(frame.topology.points.chunks(4096))
    {
        if cancelled() {
            return Err(import::import_cancelled());
        }
        for (first_point, frame_point) in first_chunk.iter().zip(frame_chunk) {
            let first_scaled = first_point.map(|coordinate| coordinate * first_scale);
            let frame_scaled = frame_point.map(|coordinate| coordinate * frame_scale);
            // 溢出仍留给原有的提交校验诊断，不能把无效坐标当作相同几何。
            if first_scaled
                .iter()
                .any(|coordinate| !coordinate.is_finite())
                || frame_scaled
                    .iter()
                    .any(|coordinate| !coordinate.is_finite())
                || first_scaled != frame_scaled
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn validate_fixed_topology(
    first: &IndexedMesh,
    next: &IndexedMesh,
    source: &FrameSource,
) -> Result<(), ProjectError> {
    if first.points.len() != next.points.len() || first.cells != next.cells {
        return Err(source.parse_error("ordered mesh connectivity differs from the first frame"));
    }
    if first.labels.len() != next.labels.len()
        || first
            .labels
            .iter()
            .any(|label| !next.labels.contains(label))
    {
        return Err(source.parse_error("mesh cell labels differ from the first frame"));
    }
    Ok(())
}

type Numbering<'a> = Vec<(&'a str, &'a [Option<f64>])>;
type FrameIds<'a> = (Numbering<'a>, Numbering<'a>);

fn frame_ids<'a>(
    source: &FrameSource,
    frame: &'a DecodedXmlGrid,
) -> Result<FrameIds<'a>, ProjectError> {
    let numbered_values = |association, explicit, common_names| {
        identity_arrays(frame, association, explicit, common_names)
            .map_err(|error| source.parse_error(&error))
    };
    Ok((
        numbered_values(
            FieldAssociation::Point,
            frame.point_id_array.as_deref(),
            &["vtkOriginalPointIds", "GlobalNodeId", "GlobalNodeIds"],
        )?,
        numbered_values(
            FieldAssociation::Cell,
            frame.cell_id_array.as_deref(),
            &["vtkOriginalCellIds", "GlobalElementId", "GlobalElementIds"],
        )?,
    ))
}

fn identity_arrays<'a>(
    frame: &'a DecodedXmlGrid,
    association: FieldAssociation,
    explicit: Option<&str>,
    common_names: &[&str],
) -> Result<Numbering<'a>, String> {
    let is_identity = |name: &str| explicit == Some(name) || common_names.contains(&name);
    if let Some((_, name)) = frame
        .skipped_arrays
        .iter()
        .find(|(kind, name)| *kind == association && is_identity(name))
    {
        return Err(format!("unsupported identity array {name}"));
    }
    let mut identities = Vec::new();
    for field in frame
        .dataset
        .fields
        .iter()
        .chain(&frame.dataset.topology.labels)
        .filter(|field| field.association == association && is_identity(&field.name))
    {
        if !field.values.iter().all(|value| {
            value.is_some_and(|id| id.fract() == 0.0 && id.abs() < 9_007_199_254_740_992.0)
        }) {
            return Err(format!("invalid identity array {}", field.name));
        }
        identities.push((field.name.as_str(), field.values.as_slice()));
    }
    if let Some(name) = explicit
        && !identities.iter().any(|(present, _)| *present == name)
    {
        return Err(format!("missing identity array {name}"));
    }
    identities.sort_unstable_by_key(|(name, _)| *name);
    Ok(identities)
}

fn retained_bytes(data: &GridDataset, keep_topology: bool, keep_points: bool) -> usize {
    let fields = data
        .fields
        .iter()
        .chain(data.topology.labels.iter().filter(|_| keep_topology))
        .fold(0_usize, |bytes, field| {
            bytes
                .saturating_add(size_of::<ScalarField>())
                .saturating_add(size_of_val(field.values.as_slice()))
                .saturating_add(field.name.len())
                .saturating_add(field.units.len())
        });
    let arrays = data.skipped_arrays.iter().fold(0_usize, |bytes, name| {
        bytes
            .saturating_add(size_of::<String>())
            .saturating_add(name.len())
    });
    let points = if keep_points {
        size_of_val(data.topology.points.as_slice())
    } else {
        0
    };
    let cells = if keep_topology {
        size_of_val(data.topology.cells.as_slice())
    } else {
        0
    };
    points
        .saturating_add(cells)
        .saturating_add(fields)
        .saturating_add(arrays)
}

fn check_decoded_budget(bytes: usize, source: &FrameSource) -> Result<(), ProjectError> {
    if bytes > MAX_DECODED_SERIES_BYTES {
        return Err(source.parse_error("decoded data exceeds the PVD import memory limit"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
