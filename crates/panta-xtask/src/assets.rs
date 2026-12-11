//! 显式提供 kit 固定的 LLVM 或 Qt 安装根。

use std::error::Error;
use std::path::Path;

use yuki_xtask::paths::Project;

use crate::paths::repository_root;

pub(super) fn install(arguments: Vec<String>) -> Result<(), Box<dyn Error>> {
    let (name, extractor) = match arguments.as_slice() {
        [name] => (name.as_str(), None),
        [name, option, extractor] if option == "--extractor" => {
            (name.as_str(), Some(Path::new(extractor)))
        }
        _ => return Err("用法：panta-xtask assets <llvm|qt> [--extractor <路径>]".into()),
    };
    let project = Project::from_root(repository_root()?.to_path_buf())?;
    let root = match name {
        #[cfg(feature = "llvm")]
        "llvm" => yuki_xtask::assets::llvm::install(&project, extractor)?,
        #[cfg(feature = "qt")]
        "qt" => yuki_xtask::assets::qt::install(&project, extractor)?,
        other => return Err(format!("制品 {other:?} 未启用；请启用对应 Cargo feature").into()),
    };
    println!("{}", root.display());
    Ok(())
}
