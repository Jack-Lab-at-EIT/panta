// 保存的 STL 快照驱动单个 VTK WebGPU viewport；计时边界由输出明确标注。
#include "../support/benchmark_statistics.hpp"
#include "../support/offscreen_vtk_renderer.hpp"
#include "mesh_frame_tracker.hpp"
#include "panta/visualization/mesh_source.hpp"
#include "panta/visualization/render_scene.hpp"
#include "project_operation_helpers.hpp"
#include "project_view_model.hpp"
#include <QEventLoop>
#include <QGuiApplication>
#include <QObject>
#include <QQuickWindow>
#include <QString>
#include <QStringList>
#include <QSysInfo>
#include <QTimer>
#include <QVariant>
#include <QtCore/qbytearrayalgorithms.h>
#include <QtCore/qnamespace.h>
#include <QtCore/qtenvironmentvariables.h>
#include <QtCore/qtversion.h>
#include <QtLogging>
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <exception>
#include <iomanip>
#include <iostream>
#include <memory>
#include <optional>
#include <ratio>
#include <string>
#include <vector>

#if defined(Q_OS_MACOS)
#include <mach/kern_return.h>
#include <mach/mach_init.h>
#include <mach/message.h>
#include <mach/task.h>
#include <mach/task_info.h>
#include <sys/resource.h>
#elif defined(Q_OS_LINUX)
#include <fstream>
#include <unistd.h>
#elif defined(Q_OS_WIN)
#include <psapi.h>
#include <windows.h>
#endif

#include <viewport/vtk_viewport.hpp>

using panta::test::finish_project_operation;

namespace {

using Clock = std::chrono::steady_clock;
using panta::bridge::ProjectViewModel;
using panta::visualization::RenderScene;
using panta::visualization::VtkViewport;

struct LoadedDocument {
    QString id;
    QString name;
    std::uint64_t mesh_payload_estimate_bytes = 0;
};

class DiagnosticPause final {
  public:
    DiagnosticPause()
        : phases_(QString::fromLocal8Bit(qgetenv("PANTA_BENCH_PAUSE_PHASE"))
                      .split(',', Qt::SkipEmptyParts)) {
        if (phases_.isEmpty()) {
            return;
        }
        duration_ms_ = qEnvironmentVariableIntValue("PANTA_BENCH_PAUSE_MS", &valid_);
        valid_ = valid_ && duration_ms_ > 0;
    }

    [[nodiscard]] bool valid() const { return valid_; }

    void at(const char* phase) const {
        if (!phases_.contains(QString::fromLatin1(phase))) {
            return;
        }
        std::cout << "diagnostic_pause phase=" << phase
                  << " pid=" << QCoreApplication::applicationPid()
                  << " duration_ms=" << duration_ms_ << '\n';
        QEventLoop loop;
        QTimer::singleShot(duration_ms_, &loop, &QEventLoop::quit);
        loop.exec();
    }

  private:
    QStringList phases_;
    int duration_ms_ = 0;
    bool valid_ = true;
};

struct MemorySample {
    std::optional<std::uint64_t> resident_bytes;
    std::optional<std::uint64_t> peak_bytes;
};

std::optional<std::uint64_t> resident_bytes() {
#if defined(Q_OS_MACOS)
    mach_task_basic_info_data_t info{};
    mach_msg_type_number_t count = MACH_TASK_BASIC_INFO_COUNT;
    if (task_info(mach_task_self(), MACH_TASK_BASIC_INFO, reinterpret_cast<task_info_t>(&info),
                  &count) != KERN_SUCCESS) {
        return std::nullopt;
    }
    return static_cast<std::uint64_t>(info.resident_size);
#elif defined(Q_OS_LINUX)
    std::ifstream statm("/proc/self/statm");
    std::uint64_t virtual_pages = 0;
    std::uint64_t resident_pages = 0;
    if (!(statm >> virtual_pages >> resident_pages)) {
        return std::nullopt;
    }
    (void)virtual_pages;
    const long page_size = sysconf(_SC_PAGESIZE);
    if (page_size <= 0) {
        return std::nullopt;
    }
    return resident_pages * static_cast<std::uint64_t>(page_size);
#elif defined(Q_OS_WIN)
    PROCESS_MEMORY_COUNTERS_EX counters{};
    counters.cb = sizeof(counters);
    if (!GetProcessMemoryInfo(GetCurrentProcess(),
                              reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&counters),
                              sizeof(counters))) {
        return std::nullopt;
    }
    return static_cast<std::uint64_t>(counters.WorkingSetSize);
#else
    return std::nullopt;
#endif
}

std::optional<std::uint64_t> peak_rss_bytes() {
#if defined(Q_OS_MACOS)
    struct rusage usage{};
    if (getrusage(RUSAGE_SELF, &usage) != 0) {
        return std::nullopt;
    }
    return static_cast<std::uint64_t>(usage.ru_maxrss);
#elif defined(Q_OS_LINUX)
    // VmHWM 是 Linux 提供的进程 RSS 高水位，单位为 kB。
    std::ifstream status("/proc/self/status");
    std::string key;
    while (status >> key) {
        if (key == "VmHWM:") {
            std::uint64_t peak_kib = 0;
            std::string unit;
            if (!(status >> peak_kib >> unit) || unit != "kB") {
                return std::nullopt;
            }
            return peak_kib * 1024U;
        }
        std::string remainder;
        std::getline(status, remainder);
    }
    return std::nullopt;
#elif defined(Q_OS_WIN)
    PROCESS_MEMORY_COUNTERS_EX counters{};
    counters.cb = sizeof(counters);
    if (!GetProcessMemoryInfo(GetCurrentProcess(),
                              reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&counters),
                              sizeof(counters))) {
        return std::nullopt;
    }
    return static_cast<std::uint64_t>(counters.PeakWorkingSetSize);
#else
    return std::nullopt;
#endif
}

double mib(std::uint64_t bytes) { return static_cast<double>(bytes) / (1024.0 * 1024.0); }

void print_memory(const char* phase, const MemorySample& sample,
                  std::uint64_t project_mesh_payload_estimate_bytes) {
    std::cout << "memory phase=" << phase << " resident_mib=";
    if (sample.resident_bytes) {
        std::cout << std::fixed << std::setprecision(2) << mib(*sample.resident_bytes);
    } else {
        std::cout << "unavailable";
    }
    std::cout << " peak_rss_mib=";
    if (sample.peak_bytes) {
        std::cout << std::fixed << std::setprecision(2) << mib(*sample.peak_bytes);
    } else {
        std::cout << "unavailable";
    }
    std::cout << " project_mesh_payload_estimate_mib=" << std::fixed << std::setprecision(2)
              << mib(project_mesh_payload_estimate_bytes) << '\n';
}

// DTO capacity estimates the raw mesh payload; this sum does not imply per-tab DTO retention.
std::uint64_t project_mesh_payload_estimate(const std::vector<LoadedDocument>& documents) {
    std::uint64_t bytes = 0;
    for (const auto& document : documents) {
        bytes += document.mesh_payload_estimate_bytes;
    }
    return bytes;
}

bool document_ready(const ProjectViewModel& view_model, const QString& id) {
    if (view_model.activeDocumentId() != id || view_model.mesh_snapshot() == nullptr) {
        return false;
    }
    const auto documents = view_model.openDocuments();
    return std::any_of(documents.cbegin(), documents.cend(), [&id](const QVariant& value) {
        const auto document = value.toMap();
        return document.value(QStringLiteral("id")).toString() == id &&
               document.value(QStringLiteral("state")).toString() == QStringLiteral("ready");
    });
}

template <typename Predicate> bool wait_until(Predicate&& ready, int timeout_ms) {
    if (ready()) {
        return true;
    }
    QEventLoop loop;
    QTimer poll;
    QTimer timeout;
    poll.setInterval(1);
    timeout.setSingleShot(true);
    QObject::connect(&poll, &QTimer::timeout, &loop, [&loop, &ready]() {
        if (ready()) {
            loop.quit();
        }
    });
    QObject::connect(&timeout, &QTimer::timeout, &loop, &QEventLoop::quit);
    poll.start();
    timeout.start(timeout_ms);
    loop.exec();
    poll.stop();
    return ready();
}

int fail(const std::string& message) {
    std::cerr << "error: " << message << '\n';
    return 1;
}

} // namespace

int main(int argc, char* argv[]) try {
    QGuiApplication app(argc, argv);
    std::cout << std::unitbuf;
    const auto arguments = app.arguments();
    if (arguments.size() < 2 || arguments.size() > 3) {
        return fail("usage: panta_project_stl_viewport_gpu_benchmark <project.panta> [samples]");
    }
    if (QGuiApplication::platformName() == QStringLiteral("offscreen") ||
        QGuiApplication::platformName() == QStringLiteral("minimal")) {
        return fail(
            "VTK benchmark requires a native graphics session (surface stays hidden by default)");
    }
    constexpr int kDefaultSamples = 31;
    bool sample_count_ok = true;
    const int kSamples =
        arguments.size() == 3 ? arguments[2].toInt(&sample_count_ok) : kDefaultSamples;
    if (!sample_count_ok || kSamples <= 0) {
        return fail("samples must be a positive integer");
    }
    const DiagnosticPause diagnostic_pause;
    if (!diagnostic_pause.valid()) {
        return fail("PANTA_BENCH_PAUSE_PHASE requires a positive PANTA_BENCH_PAUSE_MS");
    }
    const bool presentation = qgetenv("PANTA_BENCHMARK_PRESENTATION") == "1";

    std::cout << "benchmark=project_stl_viewport_gpu build="
#if defined(NDEBUG)
              << "Release"
#else
              << "Debug"
#endif
              << " qt=" << qVersion()
              << " architecture=" << QSysInfo::currentCpuArchitecture().toStdString()
              << " samples_per_document=" << kSamples
              << " malloc_stack_logging=" << qgetenv("MallocStackLogging").constData()
              << " malloc_stack_logging_no_compact="
              << qEnvironmentVariableIsSet("MallocStackLoggingNoCompact")
              << (presentation ? " metric=native_VTK_submit"
                               : " metric=offscreen_VTK_queue_completion")
              << " excludes=GPU_kernel_time_and_dedicated_VRAM\n";

    ProjectViewModel view_model;
    QQuickWindow window;
    window.resize(1280, 800);
    window.setColor(Qt::white);
    std::unique_ptr<VtkViewport> viewport;
    std::unique_ptr<panta::test::OffscreenVtkRenderer> offscreen;
    if (presentation) {
        viewport = std::make_unique<VtkViewport>(window.contentItem());
        viewport->setSize(QSizeF(1280, 800));
    } else {
        const double ratio = window.devicePixelRatio();
        offscreen = std::make_unique<panta::test::OffscreenVtkRenderer>(
            QSize(static_cast<int>(1280 * ratio), static_cast<int>(800 * ratio)));
        std::cout << "backend=" << offscreen->backend() << " mode=hidden_hardware_surface\n";
    }
    RenderScene scene;
    std::uint64_t scene_revision = 0;
    panta::test::MeshFrameTracker frames;
    panta::test::VtkRenderTiming last_timing{};
    std::string render_error;
    bool scene_initialized = !presentation;
    const auto wait_for_render = [&](const auto& ready, int timeout) {
        return wait_until([&] { return !render_error.empty() || ready(); }, timeout) &&
               render_error.empty();
    };
    const auto sync_viewport = [&]() {
        scene.revision = ++scene_revision;
        scene.mesh = view_model.mesh_snapshot();
        scene.primitive_visible = scene.mesh != nullptr || view_model.placeholder_visible();
        frames.record_scene(scene.revision, scene.mesh);
        if (presentation) {
            viewport->apply_state(scene);
        } else {
            try {
                last_timing = offscreen->render(scene);
                frames.record_frame(scene.revision);
            } catch (const std::exception& error) {
                render_error = error.what();
                std::cerr << "render: " << render_error << '\n';
            }
        }
    };
    // 连接上下文晚于所有被捕获对象构造；退出时先断开，再释放渲染与工程资源。
    QObject render_connections;
    QObject::connect(&view_model, &panta::visualization::MeshSource::meshChanged,
                     &render_connections, sync_viewport);
    const auto wait_for_document_frame = [&](const QString& id, int timeout) {
        return wait_for_render(
            [&] {
                return document_ready(view_model, id) && frames.ready(view_model.mesh_snapshot());
            },
            timeout);
    };
    if (presentation) {
        QObject::connect(viewport.get(), &VtkViewport::frameSubmitted, &render_connections,
                         [&](quint64 revision) { frames.record_frame(revision); });
        QObject::connect(viewport.get(), &VtkViewport::sceneInitialized, &render_connections,
                         [&scene_initialized] { scene_initialized = true; });
        window.show();
        if (!wait_for_render([&window] { return window.isExposed(); }, 10000)) {
            return fail("native benchmark window was not exposed");
        }
        if (!wait_for_render([&scene_initialized] { return scene_initialized; }, 30000)) {
            return fail("VTK WebGPU scene was not initialized");
        }
    } else {
        sync_viewport();
    }
    if (!wait_for_render([&] { return frames.scene_complete(); }, 30000)) {
        return fail("VTK WebGPU scene did not finish a frame");
    }
    print_memory("viewport_baseline", {resident_bytes(), peak_rss_bytes()}, 0);
    diagnostic_pause.at("viewport_baseline");

    if (!finish_project_operation(view_model, view_model.openProject(arguments[1]))) {
        return fail("openProject failed: " + view_model.error().toStdString());
    }
    const auto ids = view_model.importedPartIds();
    const auto names = view_model.importedPartNames();
    if (ids.isEmpty() || ids.size() != names.size()) {
        return fail("project has no consistent saved STL records");
    }
    std::vector<LoadedDocument> loaded;
    loaded.reserve(static_cast<std::size_t>(ids.size()));
    for (qsizetype index = 0; index < ids.size(); ++index) {
        const QString& id = ids[index];
        const auto start = Clock::now();
        view_model.openImportRecord(id);
        if (!wait_for_document_frame(id, 60000)) {
            return fail("activation or VTK frame timed out for " + names[index].toStdString());
        }
        const double elapsed_ms =
            std::chrono::duration<double, std::milli>(Clock::now() - start).count();
        const auto snapshot = view_model.mesh_snapshot();
        if (!snapshot || snapshot->vertices.empty()) {
            return fail("activation returned an empty mesh for " + names[index].toStdString());
        }
        const auto mesh_payload_estimate_bytes =
            static_cast<std::uint64_t>(snapshot->vertices.capacity()) *
                static_cast<std::uint64_t>(sizeof(snapshot->vertices[0])) +
            static_cast<std::uint64_t>(snapshot->corner_normals.capacity()) *
                static_cast<std::uint64_t>(sizeof(snapshot->corner_normals[0]));
        loaded.push_back({id, names[index], mesh_payload_estimate_bytes});
        std::cout << "initial_render file=" << names[index].toStdString()
                  << " triangles=" << snapshot->vertices.size() / 3
                  << " active_dto_capacity_mib=" << std::fixed << std::setprecision(2)
                  << mib(mesh_payload_estimate_bytes)
                  << " activation_to_frame_ms=" << std::setprecision(3) << elapsed_ms << '\n';
    }

    const auto largest = std::max_element(
        loaded.begin(), loaded.end(), [](const LoadedDocument& lhs, const LoadedDocument& rhs) {
            return lhs.mesh_payload_estimate_bytes < rhs.mesh_payload_estimate_bytes;
        });
    if (largest != loaded.end() && view_model.activeDocumentId() != largest->id) {
        view_model.activateDocument(largest->id);
        if (!wait_for_document_frame(largest->id, 30000)) {
            return fail("largest STL did not reach a VTK frame");
        }
    }
    print_memory("all_snapshots_retained_largest_active", {resident_bytes(), peak_rss_bytes()},
                 project_mesh_payload_estimate(loaded));
    diagnostic_pause.at("all_snapshots_retained_largest_active");

    for (const auto& document : loaded) {
        const auto alternate = std::find_if(
            loaded.cbegin(), loaded.cend(),
            [&document](const LoadedDocument& candidate) { return candidate.id != document.id; });
        if (alternate == loaded.cend()) {
            return fail("GPU frame sampling requires at least two imported documents");
        }
        std::vector<double> frame_samples_ms;
        std::vector<double> render_submit_samples;
        std::vector<double> render_complete_samples;
        frame_samples_ms.reserve(kSamples);
        for (int sample = 0; sample < kSamples; ++sample) {
            // ViewModel 对已活动页签不会重复发射 meshChanged；先切到另一页，
            // 让每个样本都实际经历一次目标模型的 VTK 场景更新。
            if (view_model.activeDocumentId() == document.id) {
                view_model.activateDocument(alternate->id);
                if (!wait_for_document_frame(alternate->id, 30000)) {
                    return fail("VTK alternate frame submit timed out for " +
                                alternate->name.toStdString());
                }
            }
            const auto start = Clock::now();
            view_model.activateDocument(document.id);
            if (!wait_for_document_frame(document.id, 30000)) {
                return fail("VTK frame submit timed out for " + document.name.toStdString());
            }
            frame_samples_ms.push_back(
                std::chrono::duration<double, std::milli>(Clock::now() - start).count());
            if (offscreen) {
                render_submit_samples.push_back(last_timing.submitMs);
                render_complete_samples.push_back(last_timing.completionMs);
            }
        }
        const auto summary = panta::test::summarize_timings(frame_samples_ms);
        if (!summary) {
            return fail("invalid VTK frame submission samples");
        }
        std::cout << (presentation ? "vtk_frame_submit file=" : "vtk_frame_complete file=")
                  << document.name.toStdString() << " samples=" << frame_samples_ms.size()
                  << " p50_ms=" << std::fixed << std::setprecision(3) << summary->p50
                  << " p95_ms=" << summary->p95
                  << (presentation ? " boundary=scene_change_to_VTK_submit_not_GPU_completion\n"
                                   : " boundary=scene_change_to_VTK_queue_completion\n");
        if (offscreen) {
            const auto submit = panta::test::summarize_timings(render_submit_samples);
            const auto complete = panta::test::summarize_timings(render_complete_samples);
            if (!submit || !complete) {
                return fail("Invalid offscreen render timing samples");
            }
            std::cout << "vtk_render file=" << document.name.toStdString()
                      << " submit_p50_ms=" << submit->p50 << " submit_p95_ms=" << submit->p95
                      << " completion_p50_ms=" << complete->p50
                      << " completion_p95_ms=" << complete->p95 << '\n';
        }
        std::cout << "memory_after_frame_cycles file=" << document.name.toStdString() << ' ';
        print_memory("document_complete", {resident_bytes(), peak_rss_bytes()},
                     project_mesh_payload_estimate(loaded));
        if (presentation) {
            window.setTitle(document.name);
        }
        diagnostic_pause.at("document_complete");
    }
    print_memory("after_frame_cycles", {resident_bytes(), peak_rss_bytes()},
                 project_mesh_payload_estimate(loaded));
    diagnostic_pause.at("after_frame_cycles");

    bool pause_value_ok = true;
    const int pause_ms =
        qEnvironmentVariableIsSet("PANTA_BENCH_KEEP_WINDOW_MS")
            ? qEnvironmentVariableIntValue("PANTA_BENCH_KEEP_WINDOW_MS", &pause_value_ok)
            : 0;
    if (!pause_value_ok || pause_ms < 0) {
        return fail("PANTA_BENCH_KEEP_WINDOW_MS must be a non-negative integer");
    }
    if (pause_ms > 0 && !presentation) {
        return fail("PANTA_BENCH_KEEP_WINDOW_MS requires presentation mode");
    }
    if (pause_ms > 0 && largest != loaded.end()) {
        view_model.activateDocument(largest->id);
        if (!wait_for_document_frame(largest->id, 30000)) {
            return fail("largest STL did not render before the window pause");
        }
        std::cout << "window_pause_ms=" << pause_ms
                  << " active_file=" << largest->name.toStdString() << '\n';
        QEventLoop pause_loop;
        QTimer::singleShot(pause_ms, &pause_loop, &QEventLoop::quit);
        pause_loop.exec();
    }

    for (const auto& document : loaded) {
        view_model.closeDocument(document.id);
    }
    view_model.closeDocument(QStringLiteral("welcome"));
    if (!wait_for_render(
            [&] { return !scene.mesh && !view_model.mesh_snapshot() && frames.scene_complete(); },
            30000)) {
        return fail("empty viewport frame did not submit after closing all documents");
    }
    print_memory("all_documents_closed", {resident_bytes(), peak_rss_bytes()}, 0);
    diagnostic_pause.at("all_documents_closed");
    return 0;
} catch (const std::exception& exception) {
    std::fprintf(stderr, "error: uncaught benchmark exception: %s\n", exception.what());
    return 1;
} catch (...) {
    std::fputs("error: unknown benchmark exception\n", stderr);
    return 1;
}
