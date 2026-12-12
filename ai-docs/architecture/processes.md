# Panta 进程与生命周期

[架构总览](README.md) · [CLI 使用指南](../../cli.md)

## 运行入口

| 入口 | 运行内容 | 生命周期 |
|---|---|---|
| 安装包中的 `panta.app` 或 `bin/panta[.exe]` | 原生桌面主进程。Qt/QML 管理窗口，C++ 管理 VTK 视口，Rust 应用服务管理工程、作业和资产。 | 打开工程和切换页签都发生在当前进程内。退出时先销毁 QML 引擎，再等待后台工作结束。 |
| `cargo run`、`cargo panta-run` | 开发用 Cargo 启动器定位 CMake 产物，启动原生应用并转发参数。 | 启动器等待原生应用结束并转发退出码。安装包可直接启动原生应用。 |
| 原生程序的 `mesh`、`export` | 在该次调用的原生进程内运行命令；公开 `mesh generate` 使用与桌面相同的网格子进程和工程发布服务。 | 每次命令独立启动，完成或失败后退出。 |
| `cargo run --locked -p panta-cli -- solver …` | Rust 命令行客户端启动本地求解器进行预检或计算。 | 等待求解进程，验证和报告作业结果后退出。 |

```mermaid
flowchart TD
    Launcher["Cargo 开发启动器"] --> Desktop["Panta 桌面主进程"]
    Desktop -->|原生 CLI / 桌面体网格| Mesh["Panta 网格监督器"]
    Mesh --> Worker["独立 panta-mesh-worker<br/>OCCT 与 Gmsh C++"]
    Worker -->|二进制候选和回执| Mesh
    Desktop -->|Fill 求解| Solver["外部本地求解器"]
    Cli["panta-cli"] -->|solver check / solver run| Solver
    Mesh -->|回执和候选网格| Desktop
    Solver -->|作业目录和终场摘要| Desktop
```

## 桌面网格子进程

桌面体网格作业先冻结工程、来源修订、毫米制边长、后端配方和线程上限。参数匹配且完整的已发布网格可直接复用。STEP 命令行冻结来源文件及工程修订，随后复用同一计算路径。

1. Panta 在独占暂存目录写入请求和冻结输入，等待进程内 CPU 额度后启动同目录安装的 `panta-mesh-worker`。worker 用配对的 OCCT 读入 STEP 或二进制 B-rep，并将原生形状交给同一进程内的 Gmsh。离散表面经 Rust 校验后以批量节点和三角形交接。
2. Gmsh 划分并返回节点、Tet4 和边界三角形。CAD 边界组按原始面身份排列。worker 内的 Rust 代码校验实际 Gmsh 版本、算法和已应用的线程上限，写出 `.pmesh` 候选并在回执中记录实际配方与表面策略。
3. 主进程等待退出并核对协议版本、请求 ID、配方、表面策略、终态、固定产物名和摘要。Rust 工程服务持写租约原子发布资产。失败保留已发布网格和分析绑定。
4. 取消或关闭时，主进程终止并回收计算进程，随后清理暂存并归还额度。计算进程最多运行两小时。切换页签或收起侧栏只改变显示。

协议与回归见[任务 199](../task/199-mesh-generation-worker-process.md)和[任务 201](../task/201-gmsh-mesh-backend.md)。网格来源、分析绑定和历史修订见[网格架构](mesh.md)。

## 外部本地求解器

Fill 通过本地运行描述定位独立的求解器可执行文件。Panta 冻结所选网格、边界与工艺输入，在工程的 `runs/fill/<零件 ID>/` 下为每次作业分配目录。求解器读入算例和网格文件，将日志与结果写入作业目录。Panta 在求解进程退出后检查退出状态、摘要及所需结果，再登记作业终态。停止或失败的作业目录保留，供历史追溯和诊断。

求解器协议、目录和本地运行方式见[求解器客户端](solver-integration.md)。安装包中的可选本地运行组件见[桌面打包与交付](../../package.md)。
