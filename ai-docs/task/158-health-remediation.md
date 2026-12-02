# 158 — 整体健康检查整改与回归

- 状态：done
- 阶段：应用平台与验证维护
- 依赖：[042](042-unified-llvm-toolchain.md)、[119](119-rust-cmake-layering-lint.md)、[141](141-background-step-mesh-operations.md)、[151](151-health-dashboard-fixes.md)、[157](157-mesh-quality-and-asset-performance.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-12-02 / 2026-12-03

## 范围

修复 `c5020e4` 整体健康检查确认的四项问题。Rust 经 CXX 向 Qt 传递稳定的网格取消终态；按测试注册归属处理 Linux TSan 的同步边界；让 CXX 桥接头与静态库使用同一构建身份；页签拖动测试从鼠标事件验证公开行为。核对最新 Nightly 的 TSan、覆盖率和相关平台证据。保持领域职责、公开的工程文件和界面布局，适用原型豁免。

## 验收

- 取消说明可变而终态仍为取消，普通失败保持可区分。
- Linux TSan 选择规则覆盖已核实的插桩边界，普通测试仍运行相关桥接用例。
- 干净及增量构建使用匹配制品，较新的不匹配归档不得被链接。
- 页签拖动回归由实际鼠标输入驱动，断言顺序与公开信号。
- 验证、独立评审和 PR 状态有实据，本地 `main` 与合并结果一致。

## 实施与验证记录

- 网格取消使用 `project.volume_mesh_cancelled`，不携带附加详情。Qt 按稳定码选择既有本地化消息，普通宿主错误继续携带原始详情。Rust 桥接回归覆盖生成两版、手动绑定旧版、显式预览新版、取消与失败后工程清单保持原样。
- launcher 使用同一 `panta-ffi` 构建依赖的 CXX 头与编译数据库，并按该编译单元的 Cargo 指纹定位静态归档。移除普通依赖、对应 metadata 环境变量及修改时间排序。该路径依赖仓库锁定的 Cargo 1.99 指纹布局。
- Linux TSan 通过 `ProjectViewModelExternalSyncTest` 注册归类替代逐项排除，同步边界适用三项新增用例。触发日志见 [Nightly 46608343093](https://github.com/Yuki-Nagori/panta/actions/runs/46608343093)；CMake 仅插桩 native，Rust 标准库与 Qt 同步未插桩。普通 CTest 和 ASan/UBSan 继续执行，升级插桩工具链或变更桥接同步边界后复查。
- QML 页签用真实鼠标输入验证垂直、原槽回弹和跨槽重排，保留公开信号与视觉断言。独立 Rust 回归补充 STEP 资产发布与读取、VTU 导出失败保护、显示输入跨线程所有权与诊断。未接入或优化外部求解器。
- macOS arm64 的隔离 Cargo 1.99 工作区直接使用仓库归档选择器，冷 Debug、显式主机 `--target`、Release 双编译单元及时间戳倒置后的暖构建通过，C 消费端链接并运行成功。选择器两项 Rust 回归通过。
- 当前 CTest 清单有 97 项，工程 ViewModel 38 项。模拟 Linux TSan 选择保留其中 3 项，原排除范围外只增加日志对应的 3 项。普通桥接定向测试通过 5 项，`Qml.DocumentTabs` 连续通过 5 轮，`cargo test --locked -p panta-ffi bridge_` 通过 12 项。
- 独立评审检查构建链路、桥接诊断、TSan 注册、鼠标事件与新增 Rust 测试。根据评审反馈，取消诊断只携带稳定码，常规 Qt 取消场景可检出按文案判定的旧实现。
- macOS arm64 使用 Rust/Cargo 1.99.0 完成 `cargo build --locked`。本地 Rust 覆盖率门禁函数 85.01%（1384 / 1628）、行 87.39%（14296 / 16359），均达到原有 85% 下限。
- `cargo test-plan` 因公共构建边界选中完整范围。`cargo verify-changed` 通过格式、Rust/native lint、分层检查和完整 workspace，97 项 CTest 全部通过。重建后独立复跑取消和页签两项 CTest 通过。
- Ubuntu Rust 覆盖率和 Linux TSan 在对应 PR 的 Nightly 复验，结果以 GitHub Actions 记录为准。

## Windows Nightly 回归

- [Windows ASan 首轮](https://github.com/Yuki-Nagori/panta/actions/runs/46906118454/job/143548651959)与[复跑](https://github.com/Yuki-Nagori/panta/actions/runs/46906118454/job/143567032898)均在枚举 ProjectViewModel 测试时于 `Qt6Qml.dll` / `Qt6Core.dll` 报告 `bad-free`，尚未执行用例。[普通 Windows workspace 复跑](https://github.com/Yuki-Nagori/panta/actions/runs/46906118454/job/143567031112)通过。
- 修复范围为 Qt 自动生成元对象代码的链接边界，保留 Windows ASan 的 ProjectViewModel 用例。无可见界面改动。
- 将 `Settings`、`CaeViewport` 与 `VtkViewport` 的 moc 与各自实现编译，避免测试通过聚合对象引入 QtQml 或 QtQuick。QML 类型注册与现有选测规则保持原样。
- `.clang-tidy` 使用 LLVM 22 支持的 `bugprone-suspicious-include.IgnoredRegex` 登记三个生成文件名，保留对普通实现文件包含的诊断。
- macOS arm64 重链实测 ProjectViewModel 和路径宿主测试均无 QtQml/QtQuick 未定义符号。用实际链接参数加未用库剔除重链 ProjectViewModel 后，Mach-O 加载清单不含这两个库，仍枚举 38 项。38 项工程桥接加 QML 语言切换共 39 项通过。
- 使用托管 LLVM 22.1.7 的 clang-cl 与 lld-link 做隔离 PE/COFF 回归。按 Windows 日志的 `/debug /incremental:no` 配置，两组元对象聚合或仅拆除设置组时仍导入 QtQml；两组拆开后不再导入。独立只读评审复核了 AUTOMOC、QML 注册和保留用例。实际 Windows ASan 需以修复分支执行结果为准。
- macOS arm64 的 `cargo verify-changed` 和 `cargo sanitize asan-ubsan` 分别通过 97 项 CTest。集中配置通过三处真实编译单元的 clang-tidy 复验。规则夹具确认三个登记生成文件通过，普通 `ordinary.cpp` 和未登记的 `moc_unlisted.cpp` 仍报错。
- [58408d6 的 Windows workspace](https://github.com/Yuki-Nagori/panta/actions/runs/46916157748/job/143584609278)通过。[Windows ASan](https://github.com/Yuki-Nagori/panta/actions/runs/46916157748/job/143584609460)继续定位到测试可执行文件中的 `qInitResources_qmake_Panta_Bridge` 静态初始化。普通 ProjectViewModel 测试须连接原生归档及其链接依赖，避免 Qt QML target 额外传播的 Bridge 和 Visualization 资源对象。窗口、应用和使用 QML 的测试仍需完整资源。
- macOS arm64 成品符号检查确认 ProjectViewModel 测试无两个 QML 模块资源初始化，应用和 Settings 测试均保留。桥接与语言切换 39 项通过，ASan/UBSan 桥接 38 项通过，`cargo verify-changed` 的 97 项 CTest 全部通过。独立评审检查了测试链接顺序、三平台依赖及 QML 消费者。
- [9cc8281 的 Windows workspace](https://github.com/Yuki-Nagori/panta/actions/runs/46919703958/job/143606134958)通过。[Windows ASan](https://github.com/Yuki-Nagori/panta/actions/runs/46919703958/job/143606135180)执行 83 项，Windows 编译的 37 项 ProjectViewModel 均通过，只有 `Visualization.PrimitiveScene` 在 `qInitResources_qmake_Panta_Visualization` 注册时退出。[Ubuntu 质量门禁](https://github.com/Yuki-Nagori/panta/actions/runs/46919703958/job/143606134978)发现 Wayland 依赖在可视化目录内定义，跨目录重放链接列表时不可见。为纯 C++ 测试提供在库所属目录定义的链接接口，复用原归档并去除不使用的 QML 资源初始化。
- macOS arm64 定向 ASan/UBSan 52 项通过，`cargo verify-changed` 的 97 项 CTest 和新增影响范围回归通过。检查成品确认 ProjectViewModel、路径宿主和可视化测试未链接 QML 资源初始化，应用与 QML 设置测试仍完整加载。独立评审用目录作用域夹具复现了旧方式的配置错误，新接口保留同一非全局导入库并成功链接执行。
- [1ba8715 的 Windows ASan](https://github.com/Yuki-Nagori/panta/actions/runs/46983973256/job/143832501661) 83 项全通过，包含 `Visualization.PrimitiveScene` 和 37 项 ProjectViewModel。[同轮 Ubuntu](https://github.com/Yuki-Nagori/panta/actions/runs/46983973256) 的质量门禁、覆盖率、动态检查和 CPU 样本全部成功。Windows workspace 中桥接与可视化通过，色带测试同步修复由[任务 152](152-cfd-colormap-preferences.md)记录。
