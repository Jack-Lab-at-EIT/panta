# 201 — Gmsh 体网格后端接入

- 状态：planned
- 阶段：CAE 网格扩展
- 依赖：[199](199-mesh-generation-worker-process.md)、[200](200-netgen-narrow-step-faces.md) 的对照验证
- 优先级：T0
- 负责人：待分配
- 创建 / 更新：2026-12-09 / 2026-12-09

## 目标与范围

在独立的网格计算进程内接入固定版本的 Gmsh。首期支持单型腔精确几何的 Tet4 划分，沿用现有工程生成、取消、同参复用和分析绑定契约。Netgen 保留为已支持路径，直到替代范围完成验收。

## 实施与验收

- [ ] Panta 直接锁定各目标平台的 Gmsh 官方预编译制品及校验值。由网格进程加载 Gmsh 自带的运行库，与 Panta 主进程的 OCCT 保持隔离。记录制品许可和对应源码，正式发行核对商业协议适用的版本及再分发范围。[官方制品](https://gmsh.info/#Download) · [Gmsh 许可证](https://gmsh.info/doc/texinfo/gmsh.html#License)
- [ ] 首期使用 3D Delaunay（`Mesh.Algorithm3D=1`），保留 Gmsh 自带优化（`Mesh.Optimize=1`），关闭 Netgen 后处理（`Mesh.OptimizeNetgen=0`）。沿用官方二进制内置模块。启用其他算法或后处理前，用代表性几何验证可比网格密度下的质量、求解收敛和耗时。[算法选择](https://gmsh.info/doc/texinfo/gmsh.html#Choosing-the-right-unstructured-algorithm) · [优化参数](https://gmsh.info/doc/texinfo/gmsh.html#Mesh-options)
- [ ] 首期验收后在 Tools → Mesh 提供「Frontal 网格生成」开关。默认关闭时使用 3D Delaunay，开启时使用 Gmsh 内置 Netgen 运行 Frontal（`Mesh.Algorithm3D=4`）。只有制品和当前尺寸约束支持、代表性夹具通过验收时才可开启。对要求保留已有表面网格的工作流，核对表面节点位置、三角形连通关系、CAD 面身份和体网格外边界。两种算法下均保持 Netgen 后处理关闭。
- [ ] 冻结工程来源、几何修订、后端版本和生效参数。Rust 校验候选并发布；同参复用包含后端身份和有效参数。
- [ ] 接通有效 Tet4、外边界三角形、单位与稳定的 CAD 面映射。校验零件、修复几何、浇口及边界分组，覆盖丢组、错组、进程崩溃、取消和无效输出。
- [ ] 用可分发的细长面、薄壁、筋位与浇口样例和 Netgen 对照。核对厚度方向细化、网格质量、分析量的收敛，以及可比密度下的耗时和峰值内存。
- [ ] 验证替代范围。若后续移除 Netgen，闭合 STL、已有网格的重新划分、命令行和桌面流程也须明确可用，并保证既有工程、分析绑定与历史结果仍可读取。

## 验证计划与结果

对照方法及初步结果见[细长面划分](200-netgen-narrow-step-faces.md)。完成后运行受影响验证、三平台打包与独立评审。当前仅登记，未修改应用依赖。

2026-12-09 检查 Gmsh 4.15.2 官方 SDK。macOS arm64 用 `gmsh -info`，Linux x86-64 和 Windows x86-64 分别用 `strings` 检查 `libgmsh.so.4.15.2` 和 `gmsh-4.15.dll`，各制品的构建选项均列出 Netgen。macOS 的 `otool -L` 和另两平台库的 `objdump -p` 输出均未列出独立 Netgen 动态库。

同日在 macOS arm64 先生成盒体和环带扇区的表面网格，再以 `Mesh.MeshOnlyEmpty=1` 分别用 Delaunay 和 Frontal 生成 Tet4。两种算法在这两个样例均保留了表面三角形的位置、连通关系和来源面，且四面体外边界完全匹配。Linux 和 Windows 运行验收、复杂边界与混合网格待验证。[网格选项](https://gmsh.info/doc/texinfo/gmsh.html#Mesh-options)
