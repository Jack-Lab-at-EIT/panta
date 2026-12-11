//! Panta 编译数据库的来源筛选与编译器策略。

use std::path::{Path, PathBuf};

pub use yuki_xtask::compile_database::CompileCommand;

/// 读取数据库，并将相对编译工作目录相对数据库所在目录解析。
///
/// 先解析各输入库再合并，可保留 CMake 与 CXX 数据库各自的目录基准。
pub fn read(path: &Path) -> Result<Vec<CompileCommand>, String> {
    let mut commands = yuki_xtask::compile_database::read(path)?;
    let absolute = std::path::absolute(path).map_err(|error| error.to_string())?;
    let database_dir = absolute.parent().ok_or("编译数据库缺少父目录")?;
    for command in &mut commands {
        if command.directory.is_relative() {
            command.directory = database_dir.join(&command.directory);
        }
    }
    Ok(commands)
}

pub fn write(path: &Path, commands: &[CompileCommand]) -> Result<(), String> {
    yuki_xtask::compile_database::write(path, commands)
}

/// 已由 `read` 解析工作目录的编译命令，其源文件路径。
pub fn source(command: &CompileCommand) -> PathBuf {
    command.source(Path::new(""))
}

/// 自有 C++ 与 Objective-C++ 翻译单元；头文件随实际消费者检查。
pub fn is_source(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("cpp" | "cc" | "cxx" | "mm")
    )
}

/// 同时供格式检查与增量静态分析识别公共头输入，包括已删除的路径。
pub fn is_header(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("h" | "hh" | "hpp" | "hxx")
    )
}

/// 排除构建目录、第三方与头文件；头文件随包含它的真实翻译单元检查。
pub fn owned(commands: Vec<CompileCommand>, root: &Path) -> Vec<CompileCommand> {
    let directories = [
        "native",
        "tests/cpp",
        "tests/qml",
        "tests/performance",
        "crates/panta-ffi",
    ];
    let mut commands: Vec<_> = commands
        .into_iter()
        .filter(|entry| {
            let source = source(entry);
            is_source(&source)
                && directories
                    .iter()
                    .any(|dir| source.starts_with(root.join(dir)))
        })
        .collect();
    commands.sort_by_key(source);
    commands.dedup_by_key(|entry| source(entry));
    commands
}

/// 用库模型代替指定依赖的头文件，同时保留自有头文件和真实编译选项。
pub fn exclude_include_root(command: &mut CompileCommand, root: &Path) -> Result<(), String> {
    let arguments = if let Some(arguments) = &command.arguments {
        arguments.clone()
    } else {
        shlex::split(
            command
                .command
                .as_deref()
                .ok_or("编译命令缺少 command/arguments")?,
        )
        .ok_or("编译命令包含无效引号")?
    };
    let prefixes = [
        "-isystem",
        "-imsvc",
        "-iframework",
        "/external:I",
        "-I",
        "-F",
        "/I",
    ];
    let working_directory = &command.directory;
    let mut filtered = Vec::new();
    let mut args = arguments.into_iter();
    while let Some(arg) = args.next() {
        if prefixes.contains(&arg.as_str()) {
            let path = args.next().ok_or_else(|| format!("{arg} 缺少路径"))?;
            if !working_directory.join(&path).starts_with(root) {
                filtered.extend([arg, path]);
            }
        } else if !prefixes.iter().any(|prefix| {
            arg.strip_prefix(prefix)
                .is_some_and(|path| working_directory.join(path).starts_with(root))
        }) {
            filtered.push(arg);
        }
    }
    command.arguments = Some(filtered);
    command.command = None;
    Ok(())
}

/// 比较实际编译命令中的可执行文件，阻止只安装托管资产却继续使用系统编译器。
pub fn verify(commands: &[CompileCommand], compiler: &Path) -> Result<(), String> {
    if commands.is_empty() {
        return Err("自有 C++ 编译命令为空".into());
    }
    let expected = compiler.canonicalize().map_err(|e| e.to_string())?;
    for entry in commands {
        let actual = entry.compiler(Path::new(""))?;
        let actual = if actual.is_relative() {
            entry.directory.join(actual)
        } else {
            actual
        };
        if actual
            .canonicalize()
            .map_err(|e| format!("{}：{e}", actual.display()))?
            != expected
        {
            return Err(format!(
                "{} 使用 {}，期望 {}",
                source(entry).display(),
                actual.display(),
                compiler.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(file: &str) -> CompileCommand {
        CompileCommand {
            directory: PathBuf::from("/repo"),
            file: file.into(),
            arguments: None,
            command: Some("\"/tools/LLVM 22/clang++\" -c source.cc".into()),
            output: None,
        }
    }

    #[test]
    fn resolves_relative_working_directories_against_each_database() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("panta-relative-db-{}", std::process::id()));
        let first = root.join("cmake");
        let second = root.join("ffi");
        std::fs::create_dir_all(&first).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&second).map_err(|e| e.to_string())?;
        let first_db = first.join("compile_commands.json");
        let second_db = second.join("compile_commands.json");
        let mut cmake = entry("native/main.cpp");
        cmake.directory = "work".into();
        let mut ffi = entry("src/ffi_support.cc");
        ffi.directory = "work".into();
        write(&first_db, &[cmake])?;
        write(&second_db, &[ffi])?;
        let cmake = read(&first_db)?;
        let ffi = read(&second_db)?;
        assert_eq!(source(&cmake[0]), first.join("work/native/main.cpp"));
        assert_eq!(source(&ffi[0]), second.join("work/src/ffi_support.cc"));
        std::fs::remove_dir_all(root).map_err(|e| e.to_string())
    }

    #[test]
    fn keeps_handwritten_sources_and_filters_dependency_includes() -> Result<(), String> {
        let entries = [
            "native/app/main.cpp",
            "native/qt-adapter/src/window_chrome_macos.mm",
            "tests/cpp/ffi/test.cc",
            "tests/qml/main.cpp",
            "tests/performance/gpu/viewport_benchmark.cpp",
            "crates/panta-ffi/src/ffi_support.cc",
            "target/cxxbridge/lib.rs.cc",
            "native/app/main.h",
            "native-external/file.cc",
        ]
        .map(entry)
        .to_vec();
        let selected = owned(entries, Path::new("/repo"));
        assert_eq!(selected.len(), 6);
        assert!(
            selected
                .iter()
                .any(|entry| entry.file == Path::new("crates/panta-ffi/src/ffi_support.cc"))
        );

        let mut command = entry("source.cc");
        command.command = Some(
            r#""/tools/LLVM 22/clang++" -I"/repo/target/qt/include" -isystem "/repo/target/qt/lib/Qt Core" -I /repo/native -I/repo/target/qt-extra -DQT_CORE_LIB=1 -c source.cc"#.into(),
        );
        exclude_include_root(&mut command, Path::new("/repo/target/qt"))?;
        assert_eq!(
            command.arguments,
            Some(vec![
                "/tools/LLVM 22/clang++".into(),
                "-I".into(),
                "/repo/native".into(),
                "-I/repo/target/qt-extra".into(),
                "-DQT_CORE_LIB=1".into(),
                "-c".into(),
                "source.cc".into(),
            ])
        );
        Ok(())
    }

    #[test]
    fn rejects_system_compiler_even_when_managed_binary_exists() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("panta-db-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let managed = root.join("managed compiler");
        let system = root.join("system compiler");
        for file in [&managed, &system] {
            std::fs::write(file, "binary").map_err(|e| e.to_string())?;
        }
        let mut command = entry("native/source.cc");
        command.arguments = Some(vec![managed.to_string_lossy().into_owned()]);
        verify(&[command.clone()], &managed)?;
        command.arguments = Some(vec![system.to_string_lossy().into_owned()]);
        assert!(verify(&[command], &managed).is_err());
        assert!(verify(&[], &managed).is_err());
        std::fs::remove_dir_all(root).map_err(|e| e.to_string())
    }
}
