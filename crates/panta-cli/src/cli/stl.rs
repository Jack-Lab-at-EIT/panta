//! CLI STL 命令；预览和提交均委托给 `ProjectService`。

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use panta_core::project::{ImportRecord, ProjectCommand, ProjectService, StlImportPreview};

#[derive(Debug, PartialEq, Eq)]
pub struct ImportOptions {
    units: String,
}

pub fn inspect(service: &mut ProjectService, path: PathBuf) -> Result<StlImportPreview, String> {
    service
        .inspect_stl(&path)
        .map_err(|error| error.to_string())
}

pub fn import(
    service: &mut ProjectService,
    project_path: PathBuf,
    source_path: PathBuf,
    options: ImportOptions,
) -> Result<ImportRecord, String> {
    service
        .execute(ProjectCommand::Open { path: project_path })
        .map_err(|error| error.to_string())?;
    let preview = service
        .inspect_stl(&source_path)
        .map_err(|error| error.to_string())?;
    if preview.large_mesh_warning {
        eprintln!(
            "Warning: expanded mesh data is estimated to exceed 2 GiB. Import will continue, but it may require substantial memory and disk space."
        );
    }
    service
        .import_stl(&source_path, &options.units, false)
        .map_err(|error| error.to_string())
}

pub(super) fn parse_import_options(arguments: &[OsString]) -> Result<ImportOptions, String> {
    let mut options = ImportOptions {
        units: "millimeters".to_owned(),
    };
    let mut units_seen = false;
    let mut arguments = arguments.iter();
    while let Some(option) = arguments.next() {
        let value = arguments
            .next()
            .and_then(|value| value.to_str())
            .ok_or_else(|| format!("缺少有效的 UTF-8 参数值：{}", option.to_string_lossy()))?;
        if option == OsStr::new("--units") && !units_seen {
            options.units = value.to_owned();
            units_seen = true;
        } else {
            return Err(format!(
                "未知或重复的导入选项：{}",
                option.to_string_lossy()
            ));
        }
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::{ImportOptions, parse_import_options};
    use std::ffi::OsString;

    #[test]
    fn import_options_default_to_millimeters() {
        assert_eq!(
            parse_import_options(&[]),
            Ok(ImportOptions {
                units: "millimeters".to_owned(),
            })
        );
    }

    #[test]
    fn import_options_accept_explicit_values_and_reject_bad_syntax() {
        assert_eq!(
            parse_import_options(&[OsString::from("--units"), OsString::from("inches"),]),
            Ok(ImportOptions {
                units: "inches".to_owned(),
            })
        );
        assert!(parse_import_options(&[OsString::from("--unknown"), OsString::from("x")]).is_err());
        assert!(
            parse_import_options(&[OsString::from("--mesh-type"), OsString::from("solid-3d")])
                .is_err()
        );
        assert!(parse_import_options(&[OsString::from("--units")]).is_err());
    }
}
