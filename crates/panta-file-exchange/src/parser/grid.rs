//! 外部索引网格与点场、单元场的公共契约。

use panta_mesh::{FieldAssociation, IndexedMesh, ScalarField, SurfaceSummary};

pub(crate) fn validate(dataset: &GridDataset) -> Result<SurfaceSummary, String> {
    dataset.validate()?;
    validate_surface_summary(dataset.topology.surface_summary()?)
}

/// 复核网格表面的实际显示范围。调用方在坐标换算后也应使用同一规则。
///
/// # Errors
///
/// 表面为空或坐标范围无法用有限数值表示时返回格式诊断。
pub fn validate_surface_summary(summary: SurfaceSummary) -> Result<SurfaceSummary, String> {
    if summary.triangle_count == 0 || summary.dimensions.iter().any(|size| !size.is_finite()) {
        return Err("invalid grid surface bounds".to_owned());
    }
    Ok(summary)
}

/// 按源点和单元顺序持有外部网格的拓扑及标量。坐标尺度缺失时由导入者选择。
#[derive(Debug)]
pub struct GridDataset {
    pub topology: IndexedMesh,
    pub fields: Vec<ScalarField>,
    pub skipped_arrays: Vec<String>,
    pub time: Option<f64>,
    pub millimetres_per_unit: Option<f64>,
}

/// 原生解码的串行 VTU/VTP，含全局编号属性及按关联记录的跳过数组。
pub struct DecodedXmlGrid {
    pub dataset: GridDataset,
    pub point_id_array: Option<String>,
    pub cell_id_array: Option<String>,
    pub skipped_arrays: Vec<(FieldAssociation, String)>,
}

impl GridDataset {
    /// 按来源约定收录标量。保留的单元标识进入拓扑标签，其余标量进入结果字段。
    pub fn add_scalar_field(&mut self, field: ScalarField) {
        if field.association == FieldAssociation::Cell
            && matches!(
                field.name.as_str(),
                "region_id" | "boundary_group_id" | "source_face_id"
            )
        {
            self.topology.labels.push(field);
        } else {
            self.fields.push(field);
        }
    }

    /// 复核解码后的数据。点和单元各自的顺序决定字段元组的对应关系。
    ///
    /// # Errors
    ///
    /// 拓扑、字段、时间或坐标尺度无效时返回格式诊断。
    pub fn validate(&self) -> Result<(), String> {
        self.topology.validate()?;
        self.topology.validate_fields(&self.fields)?;
        if self.time.is_some_and(|time| !time.is_finite())
            || self
                .millimetres_per_unit
                .is_some_and(|scale| !valid_scale(scale))
        {
            return Err("grid contains invalid coordinate units or time metadata".to_owned());
        }
        Ok(())
    }

    /// 原地换算到毫米，优先采用文件的毫米比例，并返回实际使用的比例。
    ///
    /// # Errors
    ///
    /// 缺少有效比例或换算结果会溢出时保留原坐标并返回诊断。
    pub fn normalize_coordinates(&mut self, requested_scale: Option<f64>) -> Result<f64, String> {
        let scale = self
            .millimetres_per_unit
            .or(requested_scale)
            .filter(|&value| valid_scale(value))
            .ok_or_else(|| "Select a length unit for the grid coordinates".to_owned())?;
        if self
            .topology
            .points
            .iter()
            .flatten()
            .any(|coordinate| !(coordinate * scale).is_finite())
        {
            return Err("grid coordinates overflow in millimetres".to_owned());
        }
        for coordinate in self.topology.points.iter_mut().flatten() {
            *coordinate *= scale;
        }
        self.millimetres_per_unit = Some(1.0);
        Ok(scale)
    }
}

fn valid_scale(value: f64) -> bool {
    value.is_finite() && value > 0.0
}
