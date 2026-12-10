//! Fill 求解运行、浇口确认与历史记录的 CXX 边界，与工程、网格和导出桥接分开生成。

use crate::fill::{
    FillRun, fill_cancel, fill_complete_validation, fill_confirm_gate,
    fill_generate_gate_candidates, fill_load_history, fill_load_mesh_plan, fill_poll, fill_start,
};

#[allow(unsafe_code)]
#[cxx::bridge(namespace = "panta::ffi")]
pub mod bridge {
    struct FillFrame {
        path: String,
        time_s: f64,
    }

    enum FillStage {
        Preparing,
        Checking,
        Running,
        Validating,
        Finalizing,
        Stopping,
        Cancelled,
        Completed,
        CompletedWithWarnings,
        Incomplete,
        Failed,
    }

    struct FillPoll {
        stage: FillStage,
        terminal: bool,
        cancellable: bool,
        archived: bool,
        detail: String,
        progress_text: String,
        fill_fraction: f64,
        /// 运行参数为 0 时，算例未提供对应的正数值。
        melt_temperature_k: f64,
        mold_temperature_k: f64,
        flow_m3_s: f64,
        nominal_fill_time_s: f64,
        injection_limit_pa: f64,
        wall_heat_transfer_w_m2k: f64,
        target_fill: f64,
        recent_progress: String,
        diagnostics: String,
        directory: String,
        frames: Vec<FillFrame>,
    }

    struct FillOverrides {
        enabled: bool,
        mold_celsius: f64,
        melt_celsius: f64,
        flow_cm3_s: f64,
        target_percent: f64,
    }

    struct FillHistory {
        started_ms: i64,
        finished_ms: i64,
        mesh_asset: String,
        mesh_revision: u64,
        mesh_reuses_source: bool,
        unavailable_reason: String,
        update: FillPoll,
    }

    struct FillMeshPlan {
        asset: String,
        mesh_revision: u64,
        mesh_reuses_source: bool,
        mesh_available: bool,
        has_gate: bool,
        gate_ready: bool,
        runtime_available: bool,
        gate: FillGatePoint,
    }

    struct FillGatePoint {
        x: f64,
        y: f64,
        z: f64,
        nx: f64,
        ny: f64,
        nz: f64,
        diameter: f64,
        area: f64,
        generated: bool,
    }

    extern "Rust" {
        type FillRun;

        fn fill_load_mesh_plan(
            project_path: &str,
            part: &str,
            profile: &str,
        ) -> Result<FillMeshPlan>;
        fn fill_load_history(project: &str, part: &str) -> Result<Vec<FillHistory>>;
        fn fill_generate_gate_candidates(
            project: &str,
            part: &str,
            asset: &str,
        ) -> Result<Vec<FillGatePoint>>;
        fn fill_confirm_gate(
            project: &str,
            part: &str,
            asset: &str,
            point: FillGatePoint,
        ) -> Result<()>;
        fn fill_start(
            profile: &str,
            mesh_project: &str,
            part: &str,
            mesh_id: &str,
            process: FillOverrides,
        ) -> Result<Box<FillRun>>;
        fn fill_poll(run: &FillRun) -> FillPoll;
        fn fill_cancel(run: &FillRun) -> bool;
        /// 终场读取成功时传空字符串，失败时传可显示的诊断。
        fn fill_complete_validation(run: &FillRun, error: &str);
    }
}
