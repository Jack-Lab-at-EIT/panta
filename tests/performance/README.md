# 网格器对照

手动比较仓库合成 STEP 与实际 Panta、Gmsh CLI。命令不安装依赖，不属于
CI 时间门禁。先构建 Panta，并解压官方 Gmsh SDK；SDK 命令行程序可在
`bin/gmsh` 找到。以下命令从仓库根目录运行：

```sh
PANTA=target/native/debug/app/panta.app/Contents/MacOS/panta
GMSH=/path/to/gmsh-4.15.2-MacOSARM-sdk/bin/gmsh
WORK=$(mktemp -d)
chmod 700 "$WORK"
```

每个 Panta 案例使用独立的空工程；生成成功后运行质量报告和 VTU 导出：

```sh
cp tests/fixtures/geometry/mesh_commands_empty.panta "$WORK/splitring.panta"
time "$PANTA" mesh generate "$WORK/splitring.panta" tests/fixtures/geometry/narrow_splitring_mm.step 0.5

cp tests/fixtures/geometry/mesh_commands_empty.panta "$WORK/sector.panta"
time "$PANTA" mesh generate "$WORK/sector.panta" tests/fixtures/geometry/narrow_annular_sector_mm.step 2
"$PANTA" mesh quality "$WORK/sector.panta" mesh-step-r1
"$PANTA" mesh export-vtu "$WORK/sector.panta" mesh-step-r1 "$WORK/sector.vtu"

cp tests/fixtures/geometry/mesh_commands_empty.panta "$WORK/box.panta"
time "$PANTA" mesh generate "$WORK/box.panta" tests/fixtures/geometry/box_mm.step 5
"$PANTA" mesh quality "$WORK/box.panta" mesh-step-r1
"$PANTA" mesh export-vtu "$WORK/box.panta" mesh-step-r1 "$WORK/box.vtu"
```

前版 Netgen 在薄环第 10 面的先行三角化失败，现行 Gmsh 路径生成网格。
质量报告给出四面体数和体积；`step_generation` 保存来源面数、配方和面 ID。
导出 VTU 的 `boundary_group_id` 和 `source_face_id` 可核对面归属。
原失败复现和历史网格器对照见[任务 200](../../ai-docs/task/200-netgen-narrow-step-faces.md)。

Gmsh 使用独立发行版的 3D Delaunay 算法和相同的全局最大边长。从临时目录
加载会话配置，固定一阶单元和优化选项。每例输出 MSH4 文件：

```sh
run_gmsh() {
    GMSH_HOME="$WORK/" "$GMSH" "$1" -3 -clmax "$2" -algo del3d -nt 1 -order 1 \
        -setnumber Mesh.MeshSizeFromCurvature 0 \
        -setnumber Mesh.MeshSizeExtendFromBoundary 1 \
        -setnumber Mesh.Optimize 1 -setnumber Mesh.OptimizeNetgen 0 \
        -format msh4 -o "$3"
}

time run_gmsh tests/fixtures/geometry/narrow_splitring_mm.step 0.5 "$WORK/splitring.msh"
time run_gmsh tests/fixtures/geometry/narrow_annular_sector_mm.step 2 "$WORK/sector.msh"
time run_gmsh tests/fixtures/geometry/box_mm.step 5 "$WORK/box.msh"
```

Gmsh 4.15.2 的一次 CLI 运行在三个输入上均生成网格，本地总耗时分别为约
1.06、0.05 和 0.06 秒。另用官方 Gmsh Python API 重新生成并读取质量，薄环
29,022 个四面体、11/11 面有三角形、网格体积 10.0381 mm³；环带扇区 465 个、
6/6 面有三角形、体积 113.5868 mm³；盒体 835 个、6/6 面有三角形、体积
6000 mm³。API 使用 `getElementsByType(2, face)`、
`getElementQualities(..., "volume")` 和 `getElementQualities(..., "minDetJac")`
检查面覆盖、体积和 Jacobian。三个案例的最小 Jacobian 均为正，解析体积分别
为 10.0556、113.4 和 6000 mm³。

`time` 记录的是整条 CLI 路径：Panta 包括进程启动和工程资产发布，Gmsh 包括
STEP 导入及网格生成。检查后可用 `rm -rf "$WORK"` 删除临时文件。

## 迁移前的 Gmsh Netgen 后处理对照

在 macOS arm64 用官方 Gmsh 4.15.2 Python API 运行同一组输入。固定单线程、
3D Delaunay 和上面的边长上限，保留 Gmsh 自带优化。每次用
`gmsh.initialize(readConfigFiles=False)` 建立会话，导入并同步 STEP 后仅对
`gmsh.model.mesh.generate(3)` 计时，各配置取三次的中位数。通过
`getElementsByType(4)` 取最终四面体，按
`getElementQualities(tags, "minSICN")` 读取形状质量，数值越大越好。将质量
从小到大排序，取索引 `len(tags) // 20` 作为第 5 百分位。下表从关闭切到启用
`Mesh.OptimizeNetgen`：

| 样例 | 生成耗时（秒） | 四面体数 | 最小质量 | 第 5 百分位 |
|---|---:|---:|---:|---:|
| 薄环 | 0.7976 → 1.8626 | 29,022 → 33,617 | 0.0193 → 0.0197 | 0.0335 → 0.0275 |
| 环带扇区 | 0.0074 → 0.0416 | 465 → 763 | 0.3226 → 0.2762 | 0.4374 → 0.3061 |
| 盒体 | 0.0119 → 0.0569 | 835 → 1,121 | 0.3455 → 0.4976 | 0.6060 → 0.6391 |

各样例的总体积在显示精度内相同，四面体数均有变化。该试验用于选择默认配置。
后续求解验收还需要在可比网格密度下比较质量分布及求解量收敛。

Gmsh 4.15.2 默认启用自身优化并关闭 Netgen 后处理。DLR 电子图书馆收录的
航空 CFD 案例在同一 Delaunay 划分策略上叠加两种优化器后，总耗时由
155 秒升到 441 秒，质量分布未稳定改善。该案例采用较早版本和不同几何与
质量指标。[Gmsh 优化选项](https://gmsh.info/doc/texinfo/gmsh.html#Mesh-options) ·
[DLR 收录案例，第 5.6 节](https://elib.dlr.de/147200/1/Putin_Paul_Bachelor.pdf#page=62)

## 同源 STEP / STL 原模型预览对照

`panta_performance_fixture --cad-pair <新目录>` 在同一 OCCT shape 上生成
`source.step` 和 `legacy_coarse.stl`，再分别经 Panta 原生工程导入路径创建
`step-project/Benchmark/Benchmark.panta` 与
`stl-project/Benchmark/Benchmark.panta`，并创建同时包含两份输入的
`combined-project/Benchmark/Benchmark.panta` 供同一视口会话切换文档。该 shape 由半径 0.04 mm 的圆环圆角面、
宽 0.03125 mm 的窄面盒和保留未倒角棱的盒体组成，单位均为毫米。锐边盒和窄面盒
包围圆环，并使用可精确表示的边界坐标，使两种输入的视口包围盒固定为
`[-2,-1,-1]` 到 `[2,1,1]` mm。脚本拒绝已存在
的输出目录，适合重复运行到全新临时路径。

从仓库根目录执行：

```sh
WORK=$(mktemp -d)
chmod 700 "$WORK"
FIXTURE=target/native/debug/performance/panta_performance_fixture
cmake --build target/native/debug --target panta_performance_fixture
"$FIXTURE" --cad-pair "$WORK/cad-pair"
```

生成器在标准输出读取 Panta 原生导入快照，分别报告两个网格的三角形数、13 个
解析面区域的覆盖计数、两者包围盒和圆环三角面边中点到解析环面的最大径向距离。
13 个覆盖 ID 为圆环面及两个盒体各自六个有坐标方程的平面。圆环截面半径为
`r=0.04 mm`，OCCT 默认角度参数为 0.5 rad；输出给出截面半径弦高
`r(1 - cos(angle / 2)) = 0.0012435 mm` 和外圆周半径 0.49 mm 对应的
`0.0152329 mm` 弦高。输出同时记录实际导入三角形上的边中点采样误差，不将
参数值冒充实测误差。二进制 STL 来自同一 OCCT shape 的传统调用
`BRepMesh_IncrementalMesh(shape, bbox_diagonal * 0.001)`，保留 OCCT 默认角度和
内部行为。STL 预检三角形数必须与真实 STL 解析后的工程显示快照相符；STEP 显示
快照由 Panta 原生 STEP 适配器生成。

可将两个单输入工程分别交给现有 CPU 激活 / 峰值 RSS 基准，或用合并工程交给
GPU 视口基准：

```sh
CPU=target/native/debug/performance/panta_bridge_project_stl_activation_cpu_benchmark
GPU=target/native/debug/performance/panta_project_stl_viewport_gpu_benchmark
"$CPU" "$WORK/cad-pair/step-project/Benchmark/Benchmark.panta" 31
"$CPU" "$WORK/cad-pair/stl-project/Benchmark/Benchmark.panta" 31
PANTA_BENCHMARK_PRESENTATION=1 "$GPU" "$WORK/cad-pair/combined-project/Benchmark/Benchmark.panta" 31
```

CPU 基准各自独立进程运行，避免进程历史峰值 RSS 污染两类输入间的对照。GPU
合并工程保留两个可切换文档；对照时固定视口窗口尺寸、相机位置与焦点、材质和
图层状态，并保存完整标准输出。删除 `$WORK` 可清理工程与输入。

查看两张原生窗口画面时，可设置 `PANTA_BENCH_PAUSE_PHASE=document_complete` 和
`PANTA_BENCH_PAUSE_MS=25000`，在每个文档采样完成后保留 25 秒。
