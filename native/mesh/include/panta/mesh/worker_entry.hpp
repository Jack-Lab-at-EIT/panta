/// 私有计算 worker 的同进程入口。
#pragma once

#include <optional>

namespace panta::mesh {

/// 参数匹配时运行 mesh worker 并返回进程退出码；普通启动返回空值。
std::optional<int> run_worker_if_requested(int argc, char* argv[]);

} // namespace panta::mesh
