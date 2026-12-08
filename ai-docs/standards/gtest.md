# C++ 测试框架（GoogleTest）

查阅日期：2026-09-16。状态：项目规范，随任务 019 落地；版本固定见 [依赖获取](dependency-acquisition.md)。

适用于 `tests/cpp/` 下自有代码的单元与行为测试。CMake 注册仍位于被测模块的 `native/**/CMakeLists.txt`；Rust 侧测试遵循 [Rust](rust.md)，目录归属和根入口见 [测试规范](testing.md)。

## 官方依据

GoogleTest 的断言在失败时输出表达式与两侧值；`EXPECT_*` 失败后继续执行，`ASSERT_*` 失败立即终止当前用例。[Primer](https://google.github.io/googletest/primer.html)

`gtest_discover_tests` 将每个用例注册为独立 CTest 测试。macOS 和 Linux 在目标链接后枚举用例。Windows 在 CTest 读取测试清单时枚举，避免测试进程与并行构建中的应用 DLL 部署争用文件。读取清单和执行测试都使用 Cargo 入口提供的托管运行库环境。[gtest_discover_tests](https://cmake.org/cmake/help/latest/module/GoogleTest.html)

## 项目规则

- 只使用 GTest 断言（`EXPECT_*`/`ASSERT_*`），不手写 `if` + 返回码断言；失败上下文靠断言自动输出，需要补充语义时用 `<<` 追加说明。
- 可继续失败、一次暴露多个问题的检查用 `EXPECT_*`；后续步骤依赖其成立的前置状态用 `ASSERT_*`。
- 命名：`TEST(套件名, 用例名)` 中套件为被测模块或类型（PascalCase），用例为行为短语（PascalCase）；名字进入 CTest 与过滤表达式，不写 `Test1` 这类无义名。
- 共享环境用 fixture（`TEST_F`），fixture 成员即测试前置/后置；用例之间不得依赖执行顺序，不用静态/全局可变状态传值。
- 浮点比较用 `EXPECT_FLOAT_EQ`/`EXPECT_DOUBLE_EQ` 或 `ASSERT_NEAR` + 显式容差，容差注明单位与依据（[验证与评审](validation-and-review.md) CAE 容差要求）；不用 `==` 或放宽阈值掩盖失败。
- 字符串比较用 `EXPECT_STREQ`/`std::string` 的 `EXPECT_EQ`，不手写 `strcmp` 包装。
- 参数化用例（`TEST_P`）仅在多实现/多输入矩阵场景使用，不为结构整齐引入；death test（`EXPECT_DEATH`）仅用于进程级不可恢复路径，使用前确认该路径确为 abort/exit 而非可恢复错误。
- mock 用于隔离模块边界的外部依赖。在 task 中说明被隔离的边界，使用 GMock 前按[固定制品清单](dependency-acquisition.md#固定清单与验证入口)核对供给条件。
- 测试源按 `tests/cpp/<module>/` 分类；二进制命名 `<被测目标>_test`（如 `panta_foundation_version_test`），构建产物只在构建树中生成，不把测试产物加入安装与导出。
- CTest 注册与过滤见[测试规范](testing.md#cqml-与-cmake)。
- 第三方隔离：本项目告警选项只作用于自有 target，不为 gtest 关闭或放宽自有告警；gtest 自身的编译选项不回灌本树。

## 验证

按[构建说明](../architecture/build-and-development.md)准备并构建测试目标，再用 CTest 清单核对独立用例及标签。失败输出应标明用例和断言上下文。发布树的测试开关与制品供给见[依赖获取规范](dependency-acquisition.md#固定清单与验证入口)。

`EXPECT_*` 使用上下文 bool 转换。遇到 IntelliSense 的 bool 类型诊断，先对照实际编译与 CTest，再按 [IDE 编译数据库](../architecture/build-and-development.md#ide-编译数据库)检查编辑器配置。
