# 202 — OCCT SDK 升级

- 状态：in-progress
- 阶段：CAE 接入基础维护
- 依赖：[038](038-native-sdk-artifact-production.md)、[204](204-remove-netgen-backend.md)
- 优先级：T0
- 负责人：待分配
- 创建 / 更新：2026-12-09 / 2026-12-09

## 目标与范围

在外部 SDK 仓库发布 OCCT 8.0.2 制品并升级 Panta 的 OCCT 8.0.1 基线。Panta 在同一 PR 中锁定配对的 OCCT 8.0.2 和 Gmsh 4.15.2 C++ SDK，并交付独立网格 worker 与 Netgen 清理。桌面和 worker 使用同一次构建的 OCCT，worker 可直接读取工程 BinTools V4 二进制 B-rep。[OCCT 8.0.2 发布说明](https://github.com/Open-Cascade-SAS/OCCT/releases/tag/V8_0_2)

## 实施与验收

- [x] 在外部 SDK 仓库退役独立 Netgen 构建与 OCCT/Netgen 配对发布入口，保留旧发布归档供已锁定的版本下载。
- [x] 从锁定版本的源码构建三平台配对 SDK，验证 CMake 配置重定位与运行库加载，并使用新标签发布。
- [x] 更新 Panta 的三平台归档校验值和版本检查。以 macOS 正式配对制品验证 STEP、IGES、单位、装配变换、面身份和缝合修复，并由安装包读取旧版 BinTools 夹具划分。
- [ ] 在 Linux、Windows 的 Panta 安装包中复验历史 `.pbrep` 工程重开及重新划分。
- [ ] 在支持平台比对预览和重新划分表现。以可分发样例核对面片完整、边界分组及解析体积。验证出现部署回归时可恢复上一版应用和对应 SDK 锁定。

## 验证计划与结果

从[依赖获取规范](../standards/dependency-acquisition.md)进入，运行受影响的构建、测试、三平台打包和独立评审。

2026-12-09 在 macOS arm64 用本地 OCCT 8.0.2 和 Netgen 6.2.2604 构建替换测试进程加载的动态库。原构建的几何导入和 Netgen 划分测试分别通过 36 项和 9 项。该试验覆盖本机运行时兼容性。替换 SDK 后重新编译、其他平台和发布制品待验。

本地 SDK 配置固定 OCCT `V8_0_2` 对应的 `83f9abe9477af36e4ca218e1468068aed052779f`，构建矩阵核对 CAD、修复、布尔、STEP 和 XCAF 的 CMake targets。新旧发布标签分开。三平台构建、制品校验和与消费基线更新待完成。

同日用该 commit 的 macOS arm64 Release 重新安装到临时目录，生产脚本生成约 28 MiB 的 `.tar.gz`。配置重定位自检和所需 CMake targets 通过。链接该 OCCT 的独立程序读入 `box_mm_worker.brep`，读取到一个实体和六个 CAD 面。

同日用应用兼容补丁的 Gmsh 4.15.2 共享库在独立自检程序中划分上述 Panta 二进制 B-rep。通过 C++ API 验证了六个 CAD 面、6,000 mm³ 解析体积、Tet4 和全部面的边界三角形。该自检直接在同一进程交接 `TopoDS_Shape`。

配对归档重新解压后，macOS arm64 C++20 自检和现有 `box_mm_worker.brep` 复验均通过。动态加载日志只引用重新解压目录中的 Gmsh 和 OCCT 库。Gmsh SDK 约 8.6 MiB，压缩归档约 3.3 MiB。SDK 生产改动已通过独立评审并合入，已触发三平台构建和配对发布，发布后更新 Panta 消费锁。[SDK PR #3](https://github.com/Jack-Lab-at-EIT/sdk-packaging/pull/3) · [配对打包](https://github.com/Jack-Lab-at-EIT/sdk-packaging/actions/runs/48325565740)

同日独立 OCCT 8.0.2 也从该合并提交发布。Panta 使用配对发布中的 OCCT，独立发布供只依赖 OCCT 的项目使用。[独立 OCCT 发布](https://github.com/Jack-Lab-at-EIT/sdk-packaging/releases/tag/sdk-occt-8.0.2)

配对发布的 macOS arm64、Linux x86_64、Windows x86_64 重定位自检和发布任务均已通过。六个二进制归档的发布校验文件与 Release API 摘要一致，其中 macOS、Windows 的下载归档独立计算 SHA-256 后也一致。Panta 在同一 SDK 锁中登记三平台的两份归档。[配对发布及对应源码](https://github.com/Jack-Lab-at-EIT/sdk-packaging/releases/tag/sdk-occt-gmsh-8.0.2-4.15.2)

macOS arm64 在仓库根目录用正式配对 SDK 运行 `ctest --test-dir target/native/release -L '^geometry$' -j2 --output-on-failure --no-tests=error`，36 项通过。Release 安装包签名检查和 worker 冒烟通过，worker 读取旧版 BinTools 夹具并保留六个 CAD 边界面。Linux 和 Windows 已通过 SDK 自检，Panta 安装包的历史工程和运行时验收仍待完成。
