# 138 — 四面体网格 VTU 检查导出

- 状态：done
- 阶段：CAE 领域模块迁移
- 依赖：[135](135-step-volume-mesh-for-molding.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-11-30 / 2026-11-30

## 范围

从选定的已保存四面体网格修订导出一个用于人工和自动检查的 `.vtu`，首个入口为 CLI。参考 `vtk-test` 的 `export_tet_mesh_vtu`，由 Rust 读取和验证资产，再写标准 `UnstructuredGrid`。[VTK XML 格式](https://docs.vtk.org/en/latest/vtk_file_formats/vtkxml_file_format.html#unstructuredgrid)

1. 保留毫米坐标、双精度节点、四面体连接与节点顺序。用四面体和边界三角形单元分别表示体和边界，通过单元数据区分体区域 ID、边界组 ID 与来源面 ID，明确数组中不适用值的含义。记录来源和网格修订。
2. 在目标目录完整写好候选文件，再发布；读取、验证、写盘或取消失败时保留原有目标。导出只读工程数据，可针对旧网格修订重复执行。
3. 导出产物用于核对体积、边界组 ID 和几何关系。[136](136-molding-solver-mesh-handoff.md) 决定实际求解输入格式，可使用该产物辅助核对分组。

## 验收与验证计划

- [x] 用独立 VTK 读取器打开盒体导出文件，核对双精度坐标、单元连接数量、类型、体积、区域和边界组。逐边界三角形验证来源面 ID 与工程资产一致。
- [x] 重开工程后导出指定修订，核对薄壁代表件的入口与壁面分组。导出后工程清单、资产摘要和当前网格修订保持一致。
- [x] 未知修订、损坏 sidecar、无效输出路径或写入失败均返回可诊断错误。已有输出保持可用，失败候选不出现在目标路径。

macOS arm64 的 `App.MeshCommands` 使用 `vtkXMLUnstructuredGridReader` 回读盒体与薄壁件，核对来源 SHA-256、修订、毫米单位、体积、11 个来源面和 4 mm² 的单一浇口顶面分组。Rust 测试验证对旧修订的导出，覆盖坏资产、未知 ID、写入失败和原子替换前取消。已安装的 macOS 应用通过 CLI 导出非空 VTU。

[Windows Nightly](https://github.com/Yuki-Nagori/panta/actions/runs/46396643992/job/141772250271) 的完整测试与 sanitizer 均只有 `App.MeshCommands` 失败，CTest 未收到具体断言。原断言只接受 LF，Windows CRT 默认将 stdout 的换行转换为 CRLF。读取质量报告时统一两种行结束符，并沿用现有 Qt 测试的 stderr 日志设置。在 macOS arm64 转换 CLI 子进程输出为 CRLF 后，盒体和薄壁件用例均通过。远端 Windows 待复验。[Microsoft CRT 文本输出](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/setmode?view=msvc-170)
