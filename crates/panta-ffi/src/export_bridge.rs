//! 文件导出目录、取消与写出命令的 CXX 边界，与工程、网格和填充桥接分开生成。

use crate::file_export::{
    ExportCancellation, ExportDestination, export_cancel, export_cancellation_new, export_catalog,
    export_destination, export_file, export_is_cancelled, vtu_source_byte_limit,
};

#[allow(unsafe_code)]
#[cxx::bridge(namespace = "panta::ffi")]
pub mod bridge {
    enum ExportKind {
        Geometry,
        Surface,
        Volume,
        Grid,
        ImportedResult,
        FillFrame,
    }

    struct ExportSelection {
        kind: ExportKind,
        part: String,
        key: String,
        /// 单帧导出的零基序号。PVD 通过输出扩展名选择整个作业。
        frame: usize,
    }

    struct ExportChoice {
        selection: ExportSelection,
        extensions: Vec<String>,
        part_name: String,
        revision: u64,
        analysis: bool,
        started_ms: i64,
        times: Vec<f64>,
    }

    unsafe extern "C++" {
        include!("panta/ffi.hpp");

        type FileExchangeBackend = crate::project_bridge::FileExchangeBackend;
    }

    extern "Rust" {
        type ExportCancellation;
        type ExportDestination;

        fn export_cancellation_new() -> Box<ExportCancellation>;
        fn export_cancel(token: &ExportCancellation);
        fn export_is_cancelled(token: &ExportCancellation) -> bool;
        /// VTU 来源的字节上限，供直接读取归档帧的原生显示适配器使用。
        fn vtu_source_byte_limit() -> u64;
        fn export_catalog(path: &str, results: bool) -> Result<Vec<ExportChoice>>;
        fn export_destination(
            project_path: &str,
            kind: ExportKind,
            path: &str,
        ) -> Result<Box<ExportDestination>>;
        fn export_file(
            project_path: &str,
            selection: &ExportSelection,
            target: Box<ExportDestination>,
            overwrite: bool,
            token: &ExportCancellation,
            backend: &FileExchangeBackend,
        ) -> Result<()>;
    }
}
