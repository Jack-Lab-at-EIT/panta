//! 从已校验的四面体网格准备单型腔输入。材料和数值配置由本地模板提供。

use super::{at_path, invalid, read_metadata};
use panta_mesh::{TetMesh, validate_cavity_connectivity, validate_tet_mesh};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

const MESH_FILE: &str = "mesh.json";
const CASE_FILE: &str = "case.json";

/// 本地输入版本和算例模板。可在同一提供者的多个作业间复用。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FillInputProfile {
    version: u32,
    mesh_schema: String,
    case_template: Value,
}

/// 已确认的充填控制。温度为 °C，流量为 cm³/s，截止量为百分比。
#[derive(Clone, Copy, Debug)]
pub struct FillProcessOverrides {
    pub mold_celsius: f64,
    pub melt_celsius: f64,
    pub flow_cm3_s: f64,
    pub target_percent: f64,
}

impl FillProcessOverrides {
    fn solver_values(self) -> io::Result<[(&'static str, f64); 4]> {
        let positive = |value: f64, diagnostic: &'static str| {
            if value.is_finite() && value > 0.0 {
                Ok(value)
            } else {
                Err(invalid(diagnostic))
            }
        };
        let fraction = self.target_percent / 100.0;
        if !(fraction > 0.0 && fraction <= 1.0) {
            return Err(invalid(
                "Fill target must be greater than 0% and at most 100%.",
            ));
        }
        Ok([
            (
                "feed_temperature_K",
                positive(
                    self.melt_celsius + 273.15,
                    "Melt temperature must be finite and above absolute zero.",
                )?,
            ),
            (
                "wall_temperature_K",
                positive(
                    self.mold_celsius + 273.15,
                    "Mold temperature must be finite and above absolute zero.",
                )?,
            ),
            (
                "volume_flow_rate_m3_s",
                positive(
                    self.flow_cm3_s * 1e-6,
                    "Flow rate must be finite and positive.",
                )?,
            ),
            ("target_fill", fraction),
        ])
    }
}

/// 从最终算例读取的工艺参数。单位为 K、m³/s、s、Pa、W/(m²·K)，填充比为 0–1。
/// `None` 表示算例未提供该项的有效值。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FillRunParameters {
    pub melt_temperature_k: Option<f64>,
    pub mold_temperature_k: Option<f64>,
    pub flow_m3_s: Option<f64>,
    pub nominal_fill_time_s: Option<f64>,
    pub injection_limit_pa: Option<f64>,
    pub wall_heat_transfer_w_m2k: Option<f64>,
    pub target_fill: Option<f64>,
}

impl FillRunParameters {
    pub(super) fn from_case(case: &Value) -> Self {
        let process = &case["process"];
        let positive_number = |key: &str| process[key].as_f64().filter(|value| *value > 0.0);
        Self {
            melt_temperature_k: positive_number("feed_temperature_K"),
            mold_temperature_k: positive_number("wall_temperature_K"),
            flow_m3_s: positive_number("volume_flow_rate_m3_s"),
            nominal_fill_time_s: positive_number("nominal_filling_time_s"),
            injection_limit_pa: positive_number("maximum_injection_pressure_Pa"),
            wall_heat_transfer_w_m2k: positive_number("wall_heat_transfer_coefficient_W_m2K"),
            target_fill: positive_number("target_fill").filter(|target| *target <= 1.0),
        }
    }
}

struct MeshDocument<'a, F> {
    schema: &'a str,
    mesh: &'a TetMesh,
    is_inlet: F,
}

impl<F: Fn(usize, u32) -> bool> Serialize for MeshDocument<'_, F> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut mesh = serializer.serialize_struct("MeshDocument", 5)?;
        mesh.serialize_field("schema", self.schema)?;
        mesh.serialize_field("length_unit", "m")?;
        let nodes = self
            .mesh
            .nodes
            .iter()
            .map(|point| point.map(|coordinate| coordinate * 0.001));
        mesh.serialize_field("nodes", &MeshSequence(nodes))?;
        let cells = self.mesh.tets.iter().map(|tet| tet.nodes);
        mesh.serialize_field("tetrahedra", &MeshSequence(cells))?;
        let faces = self
            .mesh
            .boundary
            .iter()
            .enumerate()
            .map(|(index, face)| BoundaryFace {
                nodes: face.nodes,
                kind: if (self.is_inlet)(index, face.group) {
                    "inlet"
                } else {
                    "wall"
                },
            });
        mesh.serialize_field("boundary_faces", &MeshSequence(faces))?;
        mesh.end()
    }
}

struct MeshSequence<I>(I);

impl<I: Clone + Iterator<Item: Serialize>> Serialize for MeshSequence<I> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.clone())
    }
}

#[derive(Serialize)]
struct BoundaryFace {
    nodes: [u32; 3],
    kind: &'static str,
}

impl FillInputProfile {
    /// 加载受信任的本地模板。材料、单位与数值选项由维护者配置。
    pub fn load(path: &Path) -> io::Result<Self> {
        let profile: Self = read_metadata(path, 4 * 1024 * 1024)?;
        if profile.version != 1
            || profile.mesh_schema.trim().is_empty()
            || !profile.case_template.is_object()
        {
            return Err(invalid("本地充填模板的版本、网格 schema 或算例内容无效"));
        }
        Ok(profile)
    }

    /// 准备新目录下的算例文件。边界组从 0 开始，坐标从毫米转换为米。
    /// 调用失败时保留任何原有目录，调用方可重新使用同一网格尝试。
    pub fn prepare(
        &self,
        mesh: &TetMesh,
        inlet_group: u32,
        directory: &Path,
    ) -> io::Result<PathBuf> {
        self.prepare_with_process(mesh, inlet_group, directory, None)
    }

    /// 准备新目录并返回算例文件路径。使用从 0 开始的入口组，网格坐标以毫米提供。
    /// 提供工艺覆盖时用工程流量替换模板进料方式。输入无效或写入失败时保留任何原有目录。
    pub fn prepare_with_process(
        &self,
        mesh: &TetMesh,
        inlet_group: u32,
        directory: &Path,
        overrides: Option<FillProcessOverrides>,
    ) -> io::Result<PathBuf> {
        self.prepare_with_boundaries(mesh, directory, overrides, |_, group| group == inlet_group)
            .map(|(path, _)| path)
    }

    pub(super) fn prepare_gate(
        &self,
        mesh: &TetMesh,
        gate: &panta_mesh::GatePatch,
        directory: &Path,
        overrides: Option<FillProcessOverrides>,
    ) -> io::Result<(PathBuf, FillRunParameters)> {
        let indices: std::collections::HashSet<_> = gate.face_indices.iter().copied().collect();
        self.prepare_with_boundaries(mesh, directory, overrides, |face, _| {
            indices.contains(&face)
        })
    }

    fn prepare_with_boundaries(
        &self,
        mesh: &TetMesh,
        directory: &Path,
        overrides: Option<FillProcessOverrides>,
        is_inlet: impl Fn(usize, u32) -> bool,
    ) -> io::Result<(PathBuf, FillRunParameters)> {
        let validation = validate_tet_mesh(mesh);
        if !validation.is_ok() {
            return Err(invalid(validation.issues.join("; ")));
        }
        let mut inlet = false;
        let mut wall = false;
        for (index, face) in mesh.boundary.iter().enumerate() {
            if is_inlet(index, face.group) {
                inlet = true;
            } else {
                wall = true;
            }
            if inlet && wall {
                break;
            }
        }
        if mesh.region_count != 1 || !inlet || !wall {
            return Err(invalid("充填需要单一体区域、有效入口面及其余模壁"));
        }
        validate_cavity_connectivity(mesh).map_err(invalid)?;
        let mut case = self.case_template.clone();
        case["mesh"] = serde_json::json!({ "file": MESH_FILE });
        if let Some(controls) = overrides {
            let values = controls.solver_values()?;
            let process = case
                .get_mut("process")
                .and_then(Value::as_object_mut)
                .ok_or_else(|| invalid("本地充填模板缺少工艺设置"))?;
            // 给定流量与名义充填时间是求解器的互斥进料方式。
            process.remove("nominal_filling_time_s");
            for (key, value) in values {
                process.insert(key.to_owned(), Value::from(value));
            }
        }

        let directory = std::path::absolute(directory)?;
        fs::create_dir(&directory)
            .map_err(|error| at_path("无法创建充填输入目录", &directory, error))?;
        let mesh_path = directory.join(MESH_FILE);
        let case_path = directory.join(CASE_FILE);
        let geometry = MeshDocument {
            schema: &self.mesh_schema,
            mesh,
            is_inlet,
        };
        let written =
            write_json(&mesh_path, &geometry).and_then(|()| write_json(&case_path, &case));
        if let Err(error) = written {
            let _ = fs::remove_file(mesh_path);
            let _ = fs::remove_file(case_path);
            let _ = fs::remove_dir(directory);
            return Err(error);
        }
        Ok((case_path, FillRunParameters::from_case(&case)))
    }
}

fn write_json(path: &Path, document: &impl Serialize) -> io::Result<()> {
    let write = || {
        let mut writer = BufWriter::new(File::create_new(path)?);
        serde_json::to_writer(&mut writer, document)?;
        writer.flush()
    };
    write().map_err(|error| at_path("无法写入充填输入文件", path, error))
}

#[cfg(test)]
mod tests {
    use super::{FillInputProfile, FillProcessOverrides, FillRunParameters};
    use crate::project::temp_directory;
    use panta_mesh::{GatePatch, SurfaceTriangle, TetMesh, Tetrahedron};
    use serde_json::{Value, json};
    use std::fs;
    use std::io;

    #[test]
    fn rejected_run_controls_identify_the_field() -> Result<(), Box<dyn std::error::Error>> {
        for (mold_celsius, melt_celsius, flow_cm3_s, target_percent, field) in [
            (50.0, 200.0, 2.0, 0.0, "Fill target"),
            (50.0, 200.0, 2.0, 100.1, "Fill target"),
            (-273.15, 200.0, 2.0, 100.0, "Mold temperature"),
            (50.0, -273.15, 2.0, 100.0, "Melt temperature"),
            (50.0, 200.0, f64::NAN, 100.0, "Flow rate"),
        ] {
            let controls = FillProcessOverrides {
                mold_celsius,
                melt_celsius,
                flow_cm3_s,
                target_percent,
            };
            let error = controls
                .solver_values()
                .err()
                .ok_or("invalid control accepted")?;
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert!(error.to_string().starts_with(field), "{error}");
        }
        Ok(())
    }

    #[test]
    fn prepares_explicit_boundaries_and_converts_engineering_units()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let mesh = TetMesh {
            nodes: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [0.0, 0.0, 10.0],
            ],
            tets: vec![Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0,
            }],
            boundary: vec![
                SurfaceTriangle {
                    nodes: [0, 2, 1],
                    group: 0,
                },
                SurfaceTriangle {
                    nodes: [0, 1, 3],
                    group: 1,
                },
                SurfaceTriangle {
                    nodes: [0, 3, 2],
                    group: 1,
                },
                SurfaceTriangle {
                    nodes: [1, 2, 3],
                    group: 1,
                },
            ],
            region_count: 1,
            boundary_group_count: 2,
        };
        let profile = FillInputProfile {
            version: 1,
            mesh_schema: "example.mesh.v1".to_owned(),
            case_template: json!({
                "material": { "name": "Synthetic example" },
                "process": {
                    "nominal_filling_time_s": 2.25,
                    "maximum_injection_pressure_Pa": 150e6,
                    "wall_heat_transfer_coefficient_W_m2K": 4500.0,
                }
            }),
        };
        let directory = fixture.root.join("input");
        let case = profile.prepare_with_process(
            &mesh,
            0,
            &directory,
            Some(FillProcessOverrides {
                mold_celsius: 50.0,
                melt_celsius: 230.0,
                flow_cm3_s: 2.0,
                target_percent: 98.0,
            }),
        )?;
        let input: Value = serde_json::from_slice(&fs::read(case)?)?;
        let geometry: Value = serde_json::from_slice(&fs::read(directory.join("mesh.json"))?)?;
        assert_eq!(input["mesh"]["file"], "mesh.json");
        assert_eq!(input["material"]["name"], "Synthetic example");
        assert_eq!(input["process"]["volume_flow_rate_m3_s"], 2e-6);
        assert!(input["process"].get("nominal_filling_time_s").is_none());
        assert_eq!(input["process"]["target_fill"], 0.98);
        assert_eq!(
            geometry,
            json!({
                "schema": "example.mesh.v1",
                "length_unit": "m",
                "nodes": [[0.0, 0.0, 0.0], [0.01, 0.0, 0.0], [0.0, 0.01, 0.0], [0.0, 0.0, 0.01]],
                "tetrahedra": [[0, 1, 2, 3]],
                "boundary_faces": [
                    {"nodes": [0, 2, 1], "kind": "inlet"},
                    {"nodes": [0, 1, 3], "kind": "wall"},
                    {"nodes": [0, 3, 2], "kind": "wall"},
                    {"nodes": [1, 2, 3], "kind": "wall"},
                ],
            })
        );
        assert!(
            profile
                .prepare(&mesh, 2, &fixture.root.join("invalid"))
                .is_err()
        );
        assert!(profile.prepare(&mesh, 0, &directory).is_err());
        let gate = GatePatch {
            center_mm: [2.0, 0.0, 2.0],
            normal: [0.0, -1.0, 0.0],
            face_indices: vec![1],
            area_mm2: 50.0,
        };
        let local = fixture.root.join("local-gate");
        let (_, parameters) = profile.prepare_gate(&mesh, &gate, &local, None)?;
        assert_eq!(parameters.nominal_fill_time_s, Some(2.25));
        assert_eq!(parameters.flow_m3_s, None);
        let (_, parameters) = profile.prepare_gate(
            &mesh,
            &gate,
            &fixture.root.join("gate-with-target"),
            Some(FillProcessOverrides {
                mold_celsius: 50.0,
                melt_celsius: 230.0,
                flow_cm3_s: 2.0,
                target_percent: 5.0,
            }),
        )?;
        assert_eq!(
            parameters,
            FillRunParameters {
                melt_temperature_k: Some(503.15),
                mold_temperature_k: Some(323.15),
                flow_m3_s: Some(2e-6),
                nominal_fill_time_s: None,
                injection_limit_pa: Some(150e6),
                wall_heat_transfer_w_m2k: Some(4500.0),
                target_fill: Some(0.05),
            }
        );
        let output: Value = serde_json::from_slice(&fs::read(local.join("mesh.json"))?)?;
        assert_eq!(output["boundary_faces"][1]["kind"], "inlet");
        assert_eq!(output["boundary_faces"][2]["kind"], "wall");
        assert_eq!(output["boundary_faces"][3]["kind"], "wall");
        Ok(())
    }

    #[test]
    fn rejects_disconnected_cells_with_the_same_volume_region()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let mesh = TetMesh {
            nodes: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [0.0, 0.0, 10.0],
                [20.0, 0.0, 0.0],
                [30.0, 0.0, 0.0],
                [20.0, 10.0, 0.0],
                [20.0, 0.0, 10.0],
            ],
            tets: vec![
                Tetrahedron {
                    nodes: [0, 1, 2, 3],
                    region: 0,
                },
                Tetrahedron {
                    nodes: [4, 5, 6, 7],
                    region: 0,
                },
            ],
            boundary: [0, 4]
                .into_iter()
                .flat_map(|offset| {
                    [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]]
                        .into_iter()
                        .enumerate()
                        .map(move |(index, face)| SurfaceTriangle {
                            nodes: face.map(|node| node + offset),
                            group: u32::from(index != 0 || offset != 0),
                        })
                })
                .collect(),
            region_count: 1,
            boundary_group_count: 2,
        };
        let profile = FillInputProfile {
            version: 1,
            mesh_schema: "example.mesh.v1".to_owned(),
            case_template: json!({}),
        };
        let gate = GatePatch {
            center_mm: [2.0, 2.0, 0.0],
            normal: [0.0, 0.0, -1.0],
            face_indices: vec![0],
            area_mm2: 50.0,
        };
        let directory = fixture.root.join("input");
        for result in [
            profile.prepare(&mesh, 0, &directory),
            profile
                .prepare_gate(&mesh, &gate, &directory, None)
                .map(|(path, _)| path),
        ] {
            assert!(
                matches!(&result, Err(error) if error.kind() == io::ErrorKind::InvalidData
                    && error.to_string() == "Filling requires a single face-connected cavity."),
                "{result:?}"
            );
        }
        assert!(!directory.exists());
        Ok(())
    }
}
