#pragma once

#include <condition_variable>
#include <cstddef>
#include <deque>
#include <future>
#include <mutex>
#include <stdexcept>
#include <thread>
#include <utility>
#include <vector>

namespace panta::bridge {

/// 在固定数量的线程上运行独立于 Qt 对象生命周期的后台任务。
class BackgroundWorkerPool final {
  public:
    explicit BackgroundWorkerPool(std::size_t workerCount) : m_workerCount(workerCount) {
        if (workerCount == 0) {
            throw std::invalid_argument("BackgroundWorkerPool needs at least one worker");
        }
    }

    ~BackgroundWorkerPool() { shutdown(); }

    template <typename Work> void start(Work&& work) {
        std::packaged_task<void()> task(std::forward<Work>(work));
        {
            const std::lock_guard lock(m_mutex);
            if (m_stopping) {
                throw std::logic_error("BackgroundWorkerPool is shutting down");
            }
            // 分配失败时本次任务尚未入队，下次提交可以补齐剩余的工作线程。
            m_workers.reserve(m_workerCount);
            while (m_workers.size() < m_workerCount) {
                m_workers.emplace_back([this] { run(); });
            }
            m_tasks.push_back(std::move(task));
            ++m_pending;
        }
        m_ready.notify_one();
    }

    /// 等待队列清空及已运行任务释放捕获对象。由任务池外的线程调用。
    void waitForDone() {
        std::unique_lock lock(m_mutex);
        m_idle.wait(lock, [this] { return m_pending == 0; });
    }

  private:
    void run() {
        for (;;) {
            // 等捕获对象析构后再通知等待者，例如 FillRun 在析构时回收求解器。
            {
                std::packaged_task<void()> task;
                {
                    std::unique_lock lock(m_mutex);
                    m_ready.wait(lock, [this] { return m_stopping || !m_tasks.empty(); });
                    if (m_tasks.empty()) {
                        return;
                    }
                    task = std::move(m_tasks.front());
                    m_tasks.pop_front();
                }
                task();
            }
            const std::lock_guard lock(m_mutex);
            if (--m_pending == 0) {
                m_idle.notify_all();
            }
        }
    }

    void shutdown() {
        {
            const std::lock_guard lock(m_mutex);
            m_stopping = true;
        }
        m_ready.notify_all();
        m_workers.clear();
    }

    const std::size_t m_workerCount;
    std::mutex m_mutex;
    std::condition_variable m_ready;
    std::condition_variable m_idle;
    std::deque<std::packaged_task<void()>> m_tasks;
    std::size_t m_pending = 0;
    bool m_stopping = false;
    std::vector<std::jthread> m_workers;
};

} // namespace panta::bridge
