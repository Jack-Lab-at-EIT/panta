# Panta CLI 使用指南

[返回 README](README.md) · [桌面打包与交付](package.md)

## 选择入口

| 任务 | 安装包 | 从源码运行 |
|---|---|---|
| 查看版本、生成 STEP 体网格、导出资产 | `panta` | `cargo panta-run --` |
| 创建或检查工程、导入 STL、使用本地求解器 | 通过源码构建 `panta-cli` | `cargo panta-run -p panta-cli --` |

安装包内的原生程序位于 macOS 的 `panta.app/Contents/MacOS/panta`、Linux 的 `bin/panta` 或 Windows 的 `bin\panta.exe`。下面使用 `panta` 简写，可替换为实际路径。运行源码示例时，当前目录为仓库根目录。含空格的路径及工程名应加引号。

运行 `panta --version` 查看原生程序版本。从源码可运行 `cargo panta-run -- --version`。

## 工程和 STL

以下各命令加在 `cargo panta-run -p panta-cli --` 之后。

| 命令 | 行为 |
|---|---|
| `project create <父目录> <工程名>` | 创建 `<父目录>/<工程名>/<工程名>.panta`，输出工程路径和修订。 |
| `project inspect <工程.panta>` | 读取已发布的工程清单，输出修订、导入 ID、网格资产 ID 和来源信息。若提示未决导入凭据，请在桌面重新打开工程完成恢复。 |
| `stl inspect <文件.stl>` | 预检 STL，输出三角形数量及来源坐标的三轴尺寸。STL 文件缺少内置单位。 |
| `stl import <工程.panta> <文件.stl> [--units <单位>]` | 导入 STL 并输出导入 ID 与网格资产 ID。单位可用 `millimeters`、`centimeters` 或 `inches`，默认毫米。 |

## 生成和检查 STEP 体网格

`mesh generate` 接受闭合单实体 STEP。全局最大边长的单位为毫米，成功后命令发布一个工程修订，并输出 `mesh_asset=<资产ID>`。将该 ID 用于质量查询或导出。

| 命令 | 行为 |
|---|---|
| `panta mesh generate <工程.panta> <文件.step> <最大边长>` | 用 Gmsh 生成线性四面体并提交工程。 |
| `panta mesh list <工程.panta>` | 以制表符分隔列出已提交的 STEP 网格 ID、修订号与来源 SHA-256。 |
| `panta mesh quality <工程.panta> <资产ID>` | 输出四面体数、毫米立方体积、最小内二面角和半径比分布及最差单元 ID。 |
| `panta mesh export-vtu <工程.panta> <资产ID> <输出.vtu>` | 导出四面体、边界三角形、区域和来源 CAD 面编号。 |
| `panta mesh section-vtu <工程.panta> <资产ID> <nx> <ny> <nz> <比例> <输出.vtu>` | 沿给定法向提取平面截面。比例在 0 到 1 之间，`0.5` 对应投影区间中点。截面带原四面体和区域编号。 |

源码示例创建工程，划分仓库自带的 10 × 20 × 30 mm 盒体，再列出网格 ID。

```sh
cargo panta-run -p panta-cli -- project create target/cli-demo Cavity
cargo panta-run -- mesh generate target/cli-demo/Cavity/Cavity.panta tests/fixtures/geometry/box_mm.step 8
cargo panta-run -- mesh list target/cli-demo/Cavity/Cavity.panta
```

### Gmsh 运行组件

桌面和 `mesh generate` 都会启动随包交付的 `panta-mesh-worker`，使用固定的 Gmsh 4.15.2 C++ 库。运行时保持安装目录结构即可。从源码运行时，Cargo 与 CMake 会构建同一网格 worker。查询和导出命令直接读取工程已发布的网格。[打包与运行库布局](package.md#gmsh-运行组件)

Gmsh OpenMP 单作业自动使用最多 6 线程，且受进程 CPU 预算限制。预算为进程可用逻辑 CPU 数减 1，至少 1。在启动桌面或执行 `mesh generate` 前可用 `PANTA_MESH_THREADS` 显式指定 1 到预算上限，超过 1 要求支持 OpenMP 的 Gmsh SDK。不同线程上限使用不同网格配方身份，已有网格仍可按原资产 ID 使用。

桌面在 Settings → General → Preferences 的 Mesh threads 中保存 Auto 或显式上限，从下一次网格生成起生效。启动环境中的 `PANTA_MESH_THREADS` 优先于桌面设置。命令行网格生成使用启动环境或自动上限。

## 导出工程资产和结果

用 `panta export list <工程.panta>` 查询可导出的零件与资产 ID。加 `--results` 查询结果、作业 ID 和帧数。以下命令的输出路径后可加 `--overwrite`，显式允许覆盖。

| 命令 | 输出 |
|---|---|
| `panta export step <工程.panta> <零件ID> <输出.step>` | 已保存 B-rep 的 STEP，支持 `.step` 和 `.stp`。 |
| `panta export stl <工程.panta> <零件ID> <输出.stl>` | 零件三角表面。 |
| `panta export grid <工程.panta> <零件ID> <输出.vtu>` | 已导入的网格，支持 VTU 和 Legacy VTK（`.vtk`）。 |
| `panta export mesh <工程.panta> <资产ID> <输出.vtu>` | 指定体网格修订，支持 VTU 和 Legacy VTK。 |
| `panta export result <工程.panta> <零件ID> [<帧号>] <输出.vtu>` | 导入的结果帧，支持 VTU 和 Legacy VTK。帧号从 1 开始，默认首帧。 |
| `panta export fill <工程.panta> <零件ID> <作业ID> <帧号> <输出.vtu>` | 已归档 Fill 作业的单帧，帧号从 1 开始。 |
| `panta export fill-series <工程.panta> <零件ID> <作业ID> <输出.pvd>` | 已完成作业的索引和 VTU 帧。移动时同时携带索引和帧目录。 |

## 本地求解器

以下各命令加在 `cargo panta-run -p panta-cli --` 之后。运行前准备本地求解器、运行描述和算例输入。预检与运行分别使用新目录，父目录须已存在。[本地求解器配置](ai-docs/architecture/solver-integration.md#本地运行)

| 命令 | 行为 |
|---|---|
| `solver bind-mesh <工程.panta> <导入ID> <体网格资产ID>` | 为工程内的导入零件绑定兼容的体网格修订。 |
| `solver prepare <工程.panta> <STEP 网格资产ID> <入口组编号> <输入配置.json> <新输入目录>` | 用已生成的 STEP 网格准备求解输入，入口边界组从 0 开始。 |
| `solver check <求解器描述.json> <输入文件> <新作业目录>` | 调用本地求解器预检输入。 |
| `solver run <求解器描述.json> <输入文件> <新作业目录>` | 运行准备好的算例，日志和结果保存在作业目录中。 |

脚本根据退出码判断执行结果。成功返回 `0`，命令失败返回 `2`。`panta-cli solver run` 在求解未完成时返回 `3`。原生 `mesh` 与 `export` 的参数用法错误返回 `64`。安装和依赖加载出错时，也应保留进程的标准错误输出。
