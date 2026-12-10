# 201 — Gmsh 体网格后端接入

- 状态：done
- 阶段：CAE 网格扩展
- 依赖：[199](199-mesh-generation-worker-process.md)、[200](200-netgen-narrow-step-faces.md) 的对照验证
- 优先级：T0
- 负责人：待分配
- 创建 / 更新：2026-12-09 / 2026-12-11

## 目标与范围

以 Gmsh 4.15.2 Delaunay 替换 Panta 的 Netgen 后端，覆盖桌面精确几何、闭合表面、已有网格的重划分及 STEP CLI。移除 Netgen 的编译链接、SDK 消费及打包入口。保留历史网格、分析绑定和结果读取，继续使用独立进程和原子发布。

## 实施与验收

正式交付以单次本地子进程完成体网格计算。独立 worker 在同一进程内用配对 OCCT 读取冻结的二进制 B-rep 或 STEP，调用 Gmsh C++ API，并按 OCCT 原始面身份批量提取节点和单元。离散输入保留闭壳、边方向和单连通壳检查，通过 API 批量传入顶点和三角形。两种来源共用二进制候选和回执。Rust 负责监督、网格校验、取消、两小时时限和工程原子发布。桌面与公开 CLI 共用这一入口；原型的额外子进程、文本 B-rep 与 MSH 交接随迁移删除。

worker 复用现有仓库、CMake 构建和文件协议。它与桌面一起部署，单个作业仍只启动一次计算进程。性能验收记录进程启动、交接耗时、峰值 RSS 和归档大小。组合发行的 worker 与 Gmsh 按 GPLv3 处理，应用仓库暂保留 Apache 2.0。后续商业发行另行核对 Gmsh 商业授权的覆盖范围。

- [x] 固定 macOS arm64、Linux x86-64 和 Windows x86-64 的官方 Gmsh 4.15.2 SDK 与 SHA-256。默认算法为 3D Delaunay，保留 Gmsh 自带优化。
- [x] 迁移桌面精确几何、离散闭壳及 STEP CLI 的默认生成入口，清除 Panta 独立 Netgen SDK、原生适配器、网格 DTO 和对应打包路径。
- [x] 在 macOS Release 安装包验证二进制 B-rep、带锐边离散闭壳、光滑单片闭壳和开壳诊断。
- [x] 锁定经三平台重定位自检的 OCCT 8.0.2 与无界面 Gmsh C++ SDK，并在打包流程中提供许可证与对应源码。[SDK 配对发布](https://github.com/Jack-Lab-at-EIT/sdk-packaging/releases/tag/sdk-occt-gmsh-8.0.2-4.15.2)
- [x] 核对薄环、薄壁浇口、精确几何面分组、闭合表面、同参复用和错误/取消。对保留原边界的光滑闭壳和周期圆柱逐三角形核对坐标和连通。
- [x] 三平台安装包运行 worker。macOS 重开旧工程，验证历史网格、显式绑定与结果读取，并从工程内的旧 B-rep 重新划分。
- [x] 修复独立评审发现的四项问题。Windows 清单检查只选择桌面链接命令；worker 回执绑定实际计算配方，历史网格仍可读取；CAD 面分组使用来源几何作独立断言；保留原离散表面时记录策略并在生成结果中显示提示。保持独立进程、批量网格交接和既有界面布局。
- [x] 将共享配方 JSON 登记为构建输入。仅变更该文件时，验证选择器仍覆盖 Rust、原生 SDK 供给与集成测试。
- [x] 修复 Windows runner 发现的 DLL 部署路径转义，验证带反斜杠和空格的 SDK 路径。实际 Windows 安装包重试归入跨平台验收。
- [x] 修复 Linux 开发构建中 Gmsh 无法定位配对 OCCT 传递依赖的问题。现有 Linux 网格和桌面测试的实机复验归入跨平台验收。

### SDK 裁剪边界

本次交付覆盖单腔 Tet4 和全局目标边长。局部尺寸、厚度方向细化、筋位、流道与冷却回路、Fill 求解收敛以及可比密度下的性能对照由 [206](206-gmsh-local-sizing-validation.md) 承接。Linux、Windows 从安装包打开整套历史工程的窗口验收由 [207](207-legacy-project-package-validation.md) 承接。

| 注塑 CAE 需求 | 保留的构建能力 |
|---|---|
| 型腔、流道、浇口、冷却回路和嵌件的 CAD 输入与几何编辑 | Panta OCCT 的 B-rep、STEP/XCAF 与单位转换、建模拓扑、修复缝合、布尔分区、偏移及求交 |
| 基于壁厚、曲率、浇口和流道的局部细化 | Gmsh 的 OCC 几何、GEO 解析、尺寸场、Delaunay 及所需的算法依赖 |
| 以表面网格修复或重新划分，按区域绑定材料、进胶和冷却设置 | 离散面分类和重参数化、MSH I/O、面与体分组、连通性检查 |
| 薄壁、边界层及更高级单元的后续验证 | 保留网格核心支持与 HXT，四面体以外的单元按对应任务验证 |

正式交付采用独立 worker 内的 Gmsh C++ API。SDK 生产线为 Gmsh 4.15.2 加入 OCCT 8.0.2 兼容补丁，并成对验证 ABI 与重定位。自检从 BinTools V4 恢复形状，在同一进程调用 `importShapesNativePointer`。Panta 已锁定三平台配对归档，OCCT 升级由 [202](202-occt-sdk-upgrade.md) 跟踪。

SDK 裁掉 FLTK、OpenGL 绘图、内置求解器适配及未使用的重型格式插件。OCCT 构建关闭 Draw 和独立的 Visualization 模块，保留 STEP/XCAF 传递依赖的工具库，例如 `TKV3d`。VTK 继续负责显示，外部求解器处理分析。单独的 Netgen SDK 与 Gmsh 内置 Netgen 选项均不进入裁剪产物。官方 Linux SDK 的四项额外图形运行库只由运行 Gmsh 的验证作业安装，专用制品以动态依赖检查验收。

## 验证计划与结果

对照方法及初步结果见[细长面划分](200-netgen-narrow-step-faces.md)。三平台打包与最终接入验收见[交付收尾](#交付收尾)。

2026-12-09 检查 Gmsh 4.15.2 官方 SDK。macOS arm64 用 `gmsh -info`，Linux x86-64 和 Windows x86-64 分别用 `strings` 检查 `libgmsh.so.4.15.2` 和 `gmsh-4.15.dll`，各制品的构建选项均列出 Netgen。macOS 的 `otool -L` 和另两平台库的 `objdump -p` 输出均未列出独立 Netgen 动态库。

同日在 macOS arm64 先生成盒体和环带扇区的表面网格，再以 `Mesh.MeshOnlyEmpty=1` 分别用 Delaunay 和 Frontal 生成 Tet4。两种算法在这两个样例均保留了表面三角形的位置、连通关系和来源面，且四面体外边界完全匹配。Linux 和 Windows 运行验收、复杂边界与混合网格待验证。[网格选项](https://gmsh.info/doc/texinfo/gmsh.html#Mesh-options)

### 精确几何交接

2026-12-09 在 macOS arm64 对照官方 Gmsh 4.15.2 与 Panta 的 OCCT 8.0.1。Panta BinTools V4 对盒体、薄环、环带扇区和薄浇口均被 Gmsh 的 B-rep 文本读取器拒绝。只读准备阶段由 Panta OCCT 恢复冻结的工程几何，写出无显示面片的 BRepTools V1 文本 B-rep。Gmsh 在独立地址空间读取并生成单腔 Tet4。以面积、质心、包围盒核对全部来源面，再让 Rust 验证 Tet4 和外边界。四个原始 STEP 样例及已缝合的立方体壳都通过本地原型。四组未修复样例的面积偏差低于 6.3e-12 mm²、质心偏差低于 1.6e-11 mm，包围盒偏差约 1e-7 mm。正式接入须保留来源面 ID，并拒绝面数变化、多义匹配或网格缺组。STEP 交换也通过这批原始样例，可按需单独验证。

### 性能与数值预验收

- 同一 Debug OCCT 进程内读取已驻留的 BinTools、写 BRepTools V1 和计算面描述，盒体与薄环热态分别约 0.15 ms 与 0.65 ms。该时间不含准备进程启动、工程资产读取或写盘。
- 对薄环 0.5 mm，Gmsh ASCII/Binary MSH4 的启动至退出中位数约 0.863/0.857 s，文件为 1.82/2.17 MB。盒体 0.55 mm 为 1.459/1.415 s、7.33/8.38 MB。每组 4 轮，去除首轮；两种格式的节点与单元计数一致。此规模下先用较小的 ASCII 文件和 Rust 回读，再以更大代表性输入比较格式。
- Release Rust 原型从文件回读、转换和校验 29,076 个薄环 Tet4 约 13 ms；169,697 个盒体 Tet4 约 54 ms（热态各 5 轮中位数）。源 CAD 面映射在该计时前，工程资产发布和 UI 预览在该计时后。正式端到端仍需分别记录启动、转换、求解、交接、发布与峰值 RSS。
- 本地合成 10 × 20 × 30 mm 盒体，迁移前两个后端使用同一 CAD 面作入口和同一 Fill 模板。三档 Tet4 数量分别为 Netgen/Gmsh 826/835、1,289/1,312、4,271/3,831。临时将每步流动迭代上限由 20 提到 80 后，填满时间为 2.135–2.140 s，两条路径接近；入口附近平均压力仍随网格显著变化，最细 Netgen 还有一次迭代达到上限。该案例尚未完成压力收敛验收。

### 工程接入验证

2026-12-09 在 macOS arm64 以本地 SDK 测量 Release 的完整 `mesh generate`。两种布局复用同一套 Gmsh C++ 代码和工程发布流程，每种布局各启动一次子进程。盒体目标边长 8 mm，薄环为 0.5 mm。交替运行，每种弃首轮后取 7 次中位数。

| 样例 | 独立 worker | 同一 `panta` 自启子进程 | Tet4 | 网格体积（mm³） |
|---|---:|---:|---:|---:|
| 盒体 | 0.31 s | 0.42 s | 857 | 6,000 |
| 薄环 | 1.25 s | 1.25 s | 29,036 | 10.03737 |

两种布局的单元数和体积一致。macOS Release 链接移除未使用的 Rust/CXX 对象后，独立 worker 约 1.5 MiB，另有约 8.0 MiB 的 Gmsh 共享库。桌面二进制的动态依赖中没有 Gmsh，worker 的动态依赖中没有 Qt 或 VTK。测试未量化峰值 RSS。当前保留独立 worker。

复核删除了索引资产在 worker 中整块展开为逐三角形坐标的中间分配。离散初始数组在交给 Gmsh 后释放，原边界保留规则不变。带周期侧面的 16 段圆柱在 0.35 mm 目标值下保留来源边界并完成体网格划分。父进程在读回候选网格前后检查取消；单次读取、解压和校验完成后才可响应期间到达的取消。两小时计算期限覆盖受监督的子进程。

使用正式配对 SDK，在 Apple M4 上对同一盒体以 0.55 mm 目标边长执行一次 Release `mesh generate`。得到 169,345 个 Tet4，体积 6,000 mm³，端到端 5.42 秒，系统 `time -l` 报告最大 RSS 约 206 MiB。该样本用于量级参照，未测量并行作业的合计内存。

使用正式配对制品在仓库根目录运行 `MACOSX_DEPLOYMENT_TARGET=14.4 cargo panta-run --locked --release -p panta-launcher -- package <临时目录>` 生成 macOS Release 包。安装后的 `package-mesh-worker` 冒烟验证六个来源 CAD 面、离散四面体壳的四个面组、单片光滑闭壳保留三角形和开壳错误回执。签名严格验证通过，包内 CLI 也能划分薄环。GPLv3 正文和含 `2026 Yuki` 的 worker 版权声明均随包安装。

最终 Release 构建使用 `cargo panta-run --locked -p panta-tests -- package-mesh-worker target/native/release/app` 复跑冒烟测试，逐三角形核对单片光滑闭壳与周期圆柱的边界坐标和连通关系。Windows 部署脚本以 105 个模拟 DLL 和带空格的路径验证增量复制；CMake 配置核对桌面与 worker 共用 Qt 的运行目录。分领域和最终独立评审完成。三平台安装包复验见下文交付收尾。

macOS arm64 在仓库根目录运行 `cargo verify-changed`，格式、lint 和 Rust 测试通过。Native/QML 的 148 项 CTest 中有 147 项通过。Qt 用户设置测试因沙盒阻止写入临时偏好文件而失败，允许写入后以 `ctest --test-dir target/native/debug --rerun-failed --output-on-failure --no-tests=error` 复测通过。

### 评审批次修复验证

- Windows manifest 检查使用实际桌面 exe 的 Ninja 规则，安装后与同一个 exe 比对摘要。`actionlint .github/workflows/package.yml` 通过。Ninja 1.13.2 夹具对 `app/panta.exe` 与 `panta.exe` 布局都覆盖 order-only 的 worker 依赖，验证递归查询输出两个链接命令、`commands -s` 只输出桌面规则。Windows runner 的实际 PE 清单及安装包检查见下文 Windows 打包记录。
- 根目录运行 `cargo test --locked -p panta-core --lib project::mesh_worker::tests`，监督器拒绝错误请求配方、实际运行库版本或算法不匹配及篡改回执。历史未知配方的资产仍能重开并保持分析绑定，只复用当前配方。桌面薄环同参复用及光滑闭壳原样保留的生成、预览和同参提示定向 CTest 通过。
- `App.MeshCommands` 用盒体来源面 ID 与物理平面核对 STEP 导出。正常 worker 通过，只反转面标签的临时 v3 worker 在同一测试报告面 0 不在预期平面。macOS arm64 Debug 安装包通过 `codesign --verify --deep --strict` 和包内 worker 冒烟，冻结 B-rep 也逐组核对盒体的物理平面。动态依赖检查确认只有 worker 链接 Gmsh。分领域和最终独立复查完成。
- 在 macOS arm64 仓库根目录运行 `cargo test-scope all` 成功，149 项 native/QML CTest 通过，Rust `panta-core` 216 项通过，需安装包的单项测试通过独立冒烟执行。变更格式、Clippy、CMake 分层检查、clang-tidy 和 `cargo lint cppcheck --changed` 通过。安装包 CLI 生成盒体时清单写入 `gmsh-4.15.2-delaunay-r1`，替换成未知历史配方后 `mesh list` 仍能读取该网格修订。
- 最终合并前复核新增共享配方输入路径。`cargo test --locked -p panta-tests --bin panta-tests test_scope::tests` 通过 35 项。以 `native/mesh/gmsh-recipe.json` 为唯一输入运行 `cargo run --quiet --locked -p panta-tests -- test-plan --ci`，确认选择 Rust、CMake、全量原生分析及 SDK 供给与网格集成测试。
- Windows 首轮安装包在 `panta.exe` 的构建后动作失败。生成的 DLL 脚本将 SDK 根目录中的 `\a` 当成转义字符。当前脚本逐字读取路径列表并转为 CMake 分隔符。新增 `Build.SdkDllDeployment`，在 macOS 上也用带反斜杠、空格的路径复现旧脚本失败，并确认新脚本复制的两份 DLL 内容一致。首轮 Linux 安装包通过包布局和包内 worker 验收。[首次三平台打包](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48344993160)
- Windows 实际安装包重试通过构建期链接检查、安装后的 PE manifest 检查及包内 worker 冒烟。[Windows 打包作业](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48347770521/job/148459541454)
- Linux 首轮 native 测试中，构建树的 worker 以 127 退出，动态加载器无法找到 Gmsh 依赖的 `libTKOffset.so.8.0`。安装包把两套运行库放在同一个目录，已通过冒烟。当前 Linux 构建树也在专用目录放置 Gmsh 库及 OCCT 符号链接。原生 CMake 夹具确认构建 RPATH 首选该目录，Gmsh 具有真实文件和 SONAME 链，OCCT 链接解析到 SDK 原库，安装 RPATH 仍为 `$ORIGIN/../lib`。macOS 重配后两个 SDK 构建测试通过。[Linux 失败作业](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48347234219/job/148457987134)

2026-12-09 在历史 Gmsh CLI 原型的 macOS arm64 Debug 构建中设置 `PANTA_GMSH_EXECUTABLE`，运行以下定向 CTest。薄环从 STEP 导入后以 0.5 mm 边长生成网格，清单写入固定版本及 Delaunay 标识，再以同参数复用原修订。该测试一次用时 4.58 s，包含建工程、导入、生成和复用。原始 STEP 重开后从冻结资产划分、缝合壳修复后划分也分别通过。分阶段计时与峰值 RSS 待代表性样例复核。

```sh
ctest --test-dir target/native/debug --output-on-failure \
  -R 'GmshMeshesAndReusesNarrowStepRing|ClosedStepShellIsPromotedAndMeshed|StepImportReopensAndUsesSavedGeometryForMeshTool'
```

分领域评审发现主进程同步解码 ASCII MSH 会延迟大网格取消。已将解码移至同一监督器管理的子进程，并增加 Rust 回归覆盖解码阶段的终止与版本拒绝。

### 交付收尾

- [PR #161](https://github.com/Jack-Lab-at-EIT/panta/pull/161) 已合入。合并树与 [三平台安装包运行](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48350615976) 的构建树一致，三台 runner 均从安装目录运行精确几何、锐边闭壳、光滑闭壳、周期圆柱和开壳失败用例。
- 2026-12-11 在 macOS arm64 仓库根目录执行 `cargo build --locked`、10 项定向 CTest 和 `cargo panta-run --locked -p panta-tests -- package-mesh-worker <安装目录>`，均通过。用例含精确尺寸复用、修复壳划分、保留离散边界、STEP CLI、历史结果及 Shell 操作。另有 5 项 Rust worker 回归和 44 项 geometry CTest 通过。薄壁浇口样例检查 11 个 CAD 面、4 mm² 浇口面与 364 mm³ 体积。求解与性能预验收的限制见 [206](206-gmsh-local-sizing-validation.md)。
- macOS 实窗从旧工程的修复 B-rep 生成 `1.50 mm` 新网格，原 `0.30 mm` 分析网格仍为 222 个四面体，`mesh-plan.json` 字节保持一致。旧 Fill 作业的修订 3、4 均能从各自 Logs 打开压力场。合成工程通过副本验收。
