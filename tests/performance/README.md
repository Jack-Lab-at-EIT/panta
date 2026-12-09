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

在锁定版 Netgen 上，第一条生成命令预期以退出码 2 报告
`OCC-Triangulation could not be built for face 10`，且工程修订保持 0。
这是待验证问题的基线结果，不能计作测试工具或 SDK 缺失。另两例应成功；
质量报告给出四面体数和体积。工程清单中的 `step_generation` 记录来源面数
及边界面 ID；成功生成同时通过 Panta 的体网格边界验证。需要检查导出数据时，
VTU 的 `boundary_group_id` 与 `source_face_id` 可核对 CAD 面归属。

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

## Gmsh Netgen 后处理对照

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
