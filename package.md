# Panta 桌面打包与交付

此页是桌面打包的入口。先按 [系统要求](README.md#系统要求) 准备本机工具链。在仓库根目录执行下列命令。

## 本地打包

```text
cargo panta-package
cargo panta-package "target/package/portable-debug"
cargo panta-run --locked --release -p panta-launcher -- package "target/package/portable-release"
```

第一条默认输出到 `target/package/debug`。指定安装前缀可以并行保留不同用途的包。使用 `--release` 并省略前缀时默认输出到 `target/package/release`。这些命令也可直接在 PowerShell 执行。

| 平台 | 安装后的启动入口 |
| --- | --- |
| macOS arm64 | `panta.app` |
| Windows x86_64 | `bin/panta.exe` |
| Linux x86_64 | `bin/panta` |

安装目录包含桌面程序、Qt/QML 运行库、应用链接的原生依赖，以及许可证、SDK 来源记录和 SBOM。交付时保持相对目录结构。macOS 包验证应用签名完整性，未做 Developer ID 签名或公证。Linux 目标机仍需满足系统库要求。当前交付形式是可搬迁目录及其归档，平台安装器另行规划。

macOS 先在系统临时目录部署 Qt 并检查动态库和签名，通过后才将 `panta.app` 发布到指定目录。部署失败时保留已有应用包。成功发布替换整个 `panta.app`，同目录的其他文件保持原样。

可用 Rust 冒烟测试验证安装包中的网格子进程。参数为安装目录，与 CI 使用同一入口。

```sh
cargo panta-run --locked -p panta-tests -- package-mesh-worker target/package/debug
```

## Windows 本地内部包

在本机 `3rdparty/` 下准备一个运行包，例如 `3rdparty/solid-3d-runtime/`。可执行文件须适用于目标 Windows 架构，配置使用本地维护者提供的值。打包只复制下列文件和 `licenses/` 中的普通文件。运行程序应当自包含，或依赖目标机预装的运行库。

```text
3rdparty/solid-3d-runtime/
  solver.exe
  solver.json
  fill-input.json
  licenses/
```

```json
{
  "version": 1,
  "executable": "solver.exe",
  "summary_schema": "example.result.v1"
}
```

示例中的摘要版本是合成值。把实际描述、程序和许可证保存在忽略目录里。Windows PowerShell 可用以下命令生成内部 Release 包，输出路径应为新目录。

GUI 的 Fill 还需要同目录的 `fill-input.json`。它包含 `version`（当前为 1）、`mesh_schema`（目标网格版本）及 `case_template`（目标求解器的算例对象）。由本地维护者提供真实模板，包含所需材料和数值配置。Panta 用已选网格替换模板内的网格引用。未确认工艺时使用模板中的流量或名义充填时间。确认后从工程读取熔体温度、模壁温度、流量和截止填充率，并用工程流量替换模板中的名义充填时间。复跑归档算例时，CLI 可直接使用原算例和原网格。只使用 CLI 运行现成算例时可省略此文件。

```powershell
cargo panta-run --locked --release -p panta-launcher -- package "target/package/internal-windows" --solid-3d-solver "3rdparty/solid-3d-runtime"
Test-Path "target/package/internal-windows/bin/panta.exe"
Test-Path "target/package/internal-windows/bin/solver/solid-3d/solver.exe"
Test-Path "target/package/internal-windows/bin/solver/solid-3d/solver.json"
```

只有显式的 `--solid-3d-solver` 才会随包复制本地运行组件。macOS 和 Linux 同样使用该参数，程序文件名为 `solver`。macOS 的运行组件位于 `panta.app/Contents/Resources/solver/solid-3d/`，Windows 和 Linux 位于 `bin/solver/solid-3d/`。

macOS 内部包已验证签名及安装后预检，Windows 和 Linux 的内部包仍待目标机实测。内部运行组件及其产物只用于本地交付。

## GitHub Actions 公共交付

[Package desktop builds](.github/workflows/package.yml) 使用 `workflow_dispatch` 手动触发。从 GitHub Actions 选目标分支并运行工作流。流程以 Release 配置构建三个平台，验证布局、许可及元数据，再上传各平台的单个归档。

| 平台 | 工作流归档 |
| --- | --- |
| macOS arm64 | `panta-macos-arm64.zip` |
| Windows x86_64 | `panta-windows-x86_64.zip` |
| Linux x86_64 | `panta-linux-x86_64.tar.gz` |

在对应运行的 Artifacts 下载归档，解压一次即可使用。工作流目前设定保留 1 天。公开流程调用普通打包入口，不附加本地运行组件。目前该工作流只交付测试归档，GitHub Release、平台安装器和自动更新未在此自动发布。
