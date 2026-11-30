# 071 — GoogleTest SDK 消费接入

- 状态：done
- 阶段：验证基础
- 依赖：[070 GoogleTest 三平台 SDK 制品 CI](070-googletest-sdk-ci.md)、[031 预编译 native 依赖](031-prebuilt-native-dependencies.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-09-24 / 2026-11-30

## 目标与背景

任务 070 已把 GoogleTest v1.18.0 静态 SDK 发布到 `sdk-googletest-1.18.0`。各平台归档均有 `.sha256` sidecar，且经下载实测与 GitHub Release API digest 相符。生产流程现由 [sdk-packaging](https://github.com/Jack-Lab-at-EIT/sdk-packaging) 维护。把 `BUILD_TESTING=ON` 时的 GTest 获取切换到仓库 `sdk-provision` 固定 manifest，使 `cargo test --locked --workspace` 不再触发完整 Git 历史克隆，并能在 `.toolchain/deps/sdk` 缓存已校验的包。

## 必读

- [依赖获取与固定清单](../standards/dependency-acquisition.md)
- [GoogleTest 使用规范](../standards/gtest.md)
- [031 预编译 native 依赖](031-prebuilt-native-dependencies.md)
- [070 GoogleTest SDK CI](070-googletest-sdk-ci.md)
- [注释规范](../standards/comments.md)
- [仓库文件规范](../standards/repository-hygiene.md)
- [提交规范](../standards/commits.md)
- [代码生命周期](../standards/code-lifecycle.md)
- Panta 历史 GoogleTest SDK Release（2026-10-14 重产，已于 2026-10-25 删除）；现行生产源见 [sdk-packaging Release](https://github.com/Jack-Lab-at-EIT/sdk-packaging/releases/tag/sdk-googletest-1.18.0)。

## 范围与非目标

- [Issue #95](https://github.com/Yuki-Nagori/panta/issues/95) 的文档修订以现行 manifest 为固定摘要来源，并补记 2026-10-25 重产后的消费端结果。
- 在 `sdk-provision.cmake` 登记 GoogleTest v1.18.0 与三平台 Release URL/SHA256，统一通过 `panta_require_sdk(googletest ...)` 下载、校验、解包与缓存。
- 仅 `BUILD_TESTING=ON` 时请求该 SDK，并消费导出的 `GTest::gtest` / `GTest::gtest_main` targets。
- 移除 `native/CMakeLists.txt` 中旧 FetchContent 获取方式及对应选项；不保留源码克隆回退。
- 更新依赖固定清单、任务 070 和 task index，保留上游 source SHA、SDK build ABI 与 Release 证据。
- 不改 GoogleTest 版本、不启用 GoogleMock、不新增 system package 旁路。

## 前置条件与待决策

- 三平台归档的固定 URL 和 SHA256 见 [SDK manifest](../../native/cmake/sdk-provision.cmake) 的 `googletest` 条目。当前使用 [sdk-packaging 的 `sdk-googletest-1.18.0` Release](https://github.com/Jack-Lab-at-EIT/sdk-packaging/releases/tag/sdk-googletest-1.18.0)，资产由 2026-10-25 的 [run 40164986409](https://github.com/Jack-Lab-at-EIT/sdk-packaging/actions/runs/40164986409) 按 Ubuntu 24.04 / GCC 13 基线重产。
- 归档内包含 `GTestConfig.cmake`、静态库、headers、`panta-sdk.json` 和 BSD-3-Clause license。

## 实施步骤

1. 增加 manifest 固定版本与三平台资产条目，SHA256 对照 sidecar 与实际下载。
2. 在 native testing 配置中以 `panta_require_sdk` 供给 `GTest` CONFIG package，删除 FetchContent 源码下载。
3. 同步更新依赖清单和 task 019 的现行获取路径说明。
4. 使用 Cargo 聚合入口运行三平台适用测试；确认关测试的 configure 不请求 GoogleTest，缓存命中和损坏修复走现有 sdk-provision 行为。

## 预计改动

- `native/cmake/sdk-provision.cmake`
- `native/CMakeLists.txt`
- `crates/launcher/build.rs`
- `tests/src/main.rs`
- `ai-docs/standards/dependency-acquisition.md`
- `ai-docs/standards/gtest.md`
- `ai-docs/standards/baseline.md`
- `ai-docs/architecture/build-and-development.md`
- `ai-docs/task/019-gtest-native-testing.md`
- `ai-docs/task/070-googletest-sdk-ci.md`
- [外部 GoogleTest 制品说明](https://github.com/Jack-Lab-at-EIT/sdk-packaging/blob/main/tools/sdk/releases/googletest-1.18.0.md)
- `ai-docs/task-index.md`
- `ai-docs/task/071-googletest-sdk-consumption.md`

## 清理与兼容例外

删除 `native/CMakeLists.txt` 的 GoogleTest FetchContent 声明和仅服务该获取方式的配置；没有源码或系统库 fallback，也无兼容例外。

## 验收标准

- [x] 三平台 manifest 固定正确 Release URL 与已核实 SHA256。
- [x] `BUILD_TESTING=ON` 仅通过 `panta_require_sdk` 获得 `GTest::gtest` 和 `GTest::gtest_main`，无 FetchContent/Git clone。
- [x] `BUILD_TESTING=OFF` 不请求、不下载、不查找 GoogleTest SDK。
- [x] `cargo test --locked --workspace` 在当前 macOS 平台通过；native CTest 中各 GoogleTest suite 全绿。
- [x] SDK 归档二次复用不下载；损坏 marker/哈希时按现有 provision 契约重建或拒绝。
- [x] 三平台消费 CI 使用固定资产完成构建与测试；task / index / 固定清单已同步。
- [x] 消费端 CI 使用 2026-10-14 重产的三平台资产及新 manifest 完成构建与测试；macOS 13.0 部署基线复验通过。

## 验证计划与结果

| 日期 | 环境 / 命令或场景 | 预期 | 实际结果 / 证据 |
|---|---|---|---|
| 2026-09-24 | 下载三平台历史 Release 归档及 sidecar，`shasum -a 256` 与 `tar tzf` | 当时归档摘要一致，SDK 含 CMake config、静态库、headers 与 license | 当时资产校验通过；现行摘要见前置条件。旧 Panta Release 与 tags 已于 2026-10-25 删除。 |
| 2026-09-24 | macOS：`cargo test --locked --workspace` | Rust 与 native/GoogleTest 聚合测试通过 | 两次均通过；native CTest 56/56，包含 `Build.SdkProvision` |
| 2026-09-24 | macOS：缓存命中后再次运行 `cargo test --locked --workspace` | GoogleTest staging marker 命中且不需要归档下载 | 通过；`.panta-sdk-provisioned` SHA256 与 manifest 一致，SDK `archives` 目录无归档 |
| 2026-09-24 | macOS：managed CMake configure `-DBUILD_TESTING=OFF`、`-DPANTA_ENABLE_FFI_TEST=OFF` | 不请求 GoogleTest，其他产品依赖正常配置 | 通过；cache 确认为 `BUILD_TESTING:BOOL=OFF`，configure 输出无 GoogleTest 供给步骤 |
| 2026-09-24 | macOS：`cargo run --locked -p panta-tests -- toolchain` | 当前平台解析到固定 GoogleTest SDK config | 通过；解析为 `macos-arm64/lib/cmake/GTest/GTestConfig.cmake` |
| 2026-09-24 | GitHub Actions run [35992062001](https://github.com/Yuki-Nagori/panta/actions/runs/35992062001)，Windows `cargo check and build` 与 sanitizer | 三平台固定 SDK consumer 链接与测试通过 | Windows 失败；`lld-link` 报 `testing::*`、`__mingw_vfprintf`、`__cxxabiv1` 未解析符号，输入为 MinGW `libgtest.a`，不兼容 MSVC ABI。修复和重产证据见任务 075 |
| 2026-09-24 | GitHub Actions run [35999015400](https://github.com/Yuki-Nagori/panta/actions/runs/35999015400)：下载三平台 `.sha256` sidecar，并与 Release API archive digest 对照 | 新制品摘要准确且 Release 资产完整 | 通过；三平台 sidecar 值逐一等于 Release API 对应 `.tar.gz` digest，已同步至 manifest 与本 task |
| 2026-09-24 | macOS：更新三平台摘要后运行 `cargo test --locked --workspace` | staging 用新 manifest 摘要下载/接受当前平台 SDK，native 与 Rust 测试通过 | 通过；staging marker SHA256 为 `654e87d943c68ab964da77ac3e9514900049e6f1b3c044e311017a7725cc2230`，native CTest 56/56 |
| 2026-09-24 | GitHub Actions run [35998981964](https://github.com/Yuki-Nagori/panta/actions/runs/35998981964) | 三平台 consumer CI 使用新 Release 摘要通过 | 该 run 的 commit `262ad8b` 尚未包含新 SHA；Windows 比较旧期望值与新资产 digest 后按设计拒绝，不能视为新 manifest 的消费者失败。下一次 push CI 待复验 |
| 2026-09-24 | GitHub Actions run [36001859191](https://github.com/Yuki-Nagori/panta/actions/runs/36001859191)，commit `48ea4b4` | macOS arm64、Linux x86_64、Windows x86_64 使用新 manifest 完成 build/test；Windows sanitizer 与固定 ABI 校验通过 | 全绿。三平台 Cargo build/test 均成功，Windows MSVC sanitizer 成功；Release API 的三个归档 digest 与 manifest SHA256 一致 |
| 2026-10-14 | `/tmp` 下载三平台全部 SDK 归档和 sidecar；逐包计算 SHA256、核对 sidecar/manifest，并运行 `tar -tzf` | 12 个归档的字节摘要与 sidecar、manifest 一致，归档目录表可读取 | 通过；VTK、OCCT、Netgen、GoogleTest 共 12 个归档全部匹配；消费端构建与测试后由 run 38516903553 验收通过 |
| 2026-10-14 | macOS：`CARGO_TARGET_DIR=/tmp/panta-sdk-validation-target cargo test --locked --workspace` | 更新后的 manifest 消费 GoogleTest SDK，Rust、native 与 QML 聚合测试通过 | 通过；75/75 native CTest、Rust workspace 与 QML 检查通过；临时 target 已清理 |
| 2026-10-14 | GitHub Actions main CI run [38516903553](https://github.com/Yuki-Nagori/panta/actions/runs/38516903553)，commit `d11442e` | 三平台消费更新后的 SDK manifest；Cargo 构建与测试、Rust/native/QML 及适用质量门禁通过 | 全绿；macOS arm64、Linux x86_64、Windows x86_64 均通过构建和 `cargo test --locked --workspace`。Windows 安装包阶段另有失败，属于任务 013 的部署规则，不影响 GoogleTest 消费验收 |
| 2026-10-25 | Panta 消费端 CI [run 40169893498](https://github.com/Yuki-Nagori/panta/actions/runs/40169893498) | Ubuntu 24.04 消费重产后的 SDK | 当次 Ubuntu 构建、Rust L1/L2 测试和 native/QML CTest 均通过，见 [031 验证记录](031-prebuilt-native-dependencies.md)。 |
| 2026-11-30 | [Issue #95](https://github.com/Yuki-Nagori/panta/issues/95) 文档修订，使用 `gh release view` 核对现行 Release API | 三个平台归档的 API digest 等于 manifest 固定的 SHA256 | macOS arm64、Linux x86_64、Windows x86_64 三项均匹配。 |

## 风险与回退

SDK 的静态库 ABI 必须匹配消费者的系统标准库和 Windows CRT。任务 070 早期 Windows 生产自检未覆盖该边界，run 35992062001 已暴露 MinGW/MSVC 不匹配；任务 075 固定生产工具链并重产归档。run 36001859191 已验证更新后的 manifest 与三平台消费者，其中 Windows build 和 sanitizer 通过。Release 资产被删除或哈希变化时 manifest 强校验会阻断 configure，不回退系统包或源码克隆；恢复对应资产或回退整笔消费接入即可。

## 决策与工作记录

- 2026-09-24：维护者确认三平台 SDK 已打包，开始登记 manifest 并接入 Cargo 测试构建。
- 2026-09-24：创建任务。
- 2026-09-24：平台支持限定为 macOS arm64、Linux x86_64、Windows x86_64；其他 OS/架构组合明确报错。
- 2026-09-24：完成 manifest、CMake 消费、toolchain 检查及文档迁移；macOS 聚合测试两次通过、`BUILD_TESTING=OFF` configure 和 toolchain 检查通过。等待三平台消费者 CI 结果后关闭任务。
- 2026-09-24：run 35992062001 的 Linux/macOS consumer checks 通过，但 Windows normal build 和 sanitizer 均在链接 GTest 时失败；确认 Release Windows `libgtest.a` 是 MinGW ABI。跟踪任务 075 将修复 Windows producer、自检与资产摘要。
- 2026-09-24：run 36001859191 在三平台完成 Cargo build/test，Windows sanitizer 及 Linux native/QML 检查也通过；Release API digest 与 manifest SHA256 匹配，关闭消费接入任务。
- 2026-10-14：生产任务 070 按 macOS 13.0 目标重产并替换所有 GoogleTest 平台资产。manifest 已更新为新摘要；任务重新标记 in-progress，等待消费端 CI 对更新后的归档完成构建与测试验收。

## 完成摘要

GoogleTest 静态 SDK 通过固定 URL/SHA256 manifest 供给；移除 FetchContent；仅支持 macOS arm64、Linux x86_64、Windows x86_64。2026-10-14 三平台资产按 macOS 13.0 目标重产后，main CI run 38516903553 已通过三平台构建和聚合测试，消费接入验收完成。桌面安装包的 Windows 路径问题由任务 013 跟进。
