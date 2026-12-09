#include "project_view_model.hpp"

#include "background_worker_pool.hpp"
#include "import_interaction_controller.hpp"
#include "panta/visualization/mesh_source.hpp"
#include "panta/visualization/result_colormap.hpp"
#include "panta_ffi.h"
#include "path_host.hpp"
#include "project_view_model_pools.hpp"
#include "vtu_result_controller.hpp"
#include <QColor>
#include <QCoreApplication>
#include <QDir>
#include <QFuture>
#include <QFutureWatcher>
#include <QLatin1Char>
#include <QMetaType>
#include <QObject>
#include <QPromise>
#include <QString>
#include <QUrl>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qnamespace.h>
#include <QtCore/qtmetamacros.h>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <functional>
#include <future>
#include <memory>
#include <optional>
#include <panta/qt_adapter/standard_paths.hpp>
#include <rust/cxx.h>
#include <string>
#include <utility>

namespace panta::bridge {

namespace {

QString project_operation_name(ffi::ProjectOperationKind kind) {
    using enum ffi::ProjectOperationKind;
    switch (kind) {
    case Create:
        return QStringLiteral("create");
    case Open:
        return QStringLiteral("open");
    case Save:
        return QStringLiteral("save");
    case AnalysisSequence:
        return QStringLiteral("analysis-sequence");
    case SetAnalysisMeshType:
        return QStringLiteral("analysis-mesh-type");
    }
    return {};
}

QString default_project_location() {
    const QString documents =
        panta::qt_adapter::standard_location(panta::qt_adapter::StandardLocation::Documents);
    return documents.isEmpty() ? QString{} : QDir(documents).filePath(QStringLiteral("panta"));
}

QString translated_project_error(const QString& code) {
    const QString message_key =
        QString::fromUtf8(panta::ffi::project_error_message_key(code.toStdString()));
    return QCoreApplication::translate("ProjectViewModel", message_key.toUtf8().constData());
}

QVariantList choice_catalog(const rust::Vec<panta::ffi::ChoiceDefinition>& catalog) {
    QVariantList result;
    for (const auto& entry : catalog) {
        result.append(
            QVariantMap{{QStringLiteral("id"), QString::fromUtf8(entry.id)},
                        {QStringLiteral("sourceText"), QString::fromUtf8(entry.source_text)}});
    }
    return result;
}

QVariantMap material_definition(const panta::ffi::MaterialDefinition& material) {
    QVariantList properties;
    for (const auto& property : material.properties) {
        properties.append(
            QVariantMap{{QStringLiteral("sourceText"), QString::fromUtf8(property.source_text)},
                        {QStringLiteral("value"), QString::fromUtf8(property.value)}});
    }
    return {{QStringLiteral("familySourceText"), QString::fromUtf8(material.family_source_text)},
            {QStringLiteral("id"), QString::fromUtf8(material.id)},
            {QStringLiteral("sourceText"), QString::fromUtf8(material.source_text)},
            {QStringLiteral("properties"), properties}};
}

QVariantList variable_values(const rust::Vec<panta::ffi::VariableValue>& values) {
    QVariantList result;
    result.reserve(static_cast<qsizetype>(values.size()));
    for (const auto& value : values) {
        result.append(QVariantMap{{QStringLiteral("name"), QString::fromUtf8(value.name)},
                                  {QStringLiteral("type"), QString::fromUtf8(value.value_type)},
                                  {QStringLiteral("value"), QString::fromUtf8(value.value)}});
    }
    return result;
}

QVariantList variable_diagnostics(const rust::Vec<panta::ffi::VariableDiagnostic>& diagnostics) {
    QVariantList result;
    result.reserve(static_cast<qsizetype>(diagnostics.size()));
    for (const auto& diagnostic : diagnostics) {
        result.append(QVariantMap{
            {QStringLiteral("code"), QString::fromUtf8(diagnostic.code)},
            {QStringLiteral("message"), QString::fromUtf8(diagnostic.message)},
            {QStringLiteral("startOffset"),
             QVariant::fromValue<qulonglong>(diagnostic.start_offset)},
            {QStringLiteral("endOffset"), QVariant::fromValue<qulonglong>(diagnostic.end_offset)},
            {QStringLiteral("line"), QVariant::fromValue<qulonglong>(diagnostic.line)},
            {QStringLiteral("column"), QVariant::fromValue<qulonglong>(diagnostic.column)}});
    }
    return result;
}

} // namespace

using detail::native_preview_pool;
using detail::project_worker_pool;

ProjectViewModel::ProjectViewModel(QObject* parent)
    : MeshSource(parent), m_defaultLocation(default_project_location()),
      m_analysisSequences(choice_catalog(panta::ffi::analysis_sequence_catalog())),
      m_meshTypes(choice_catalog(panta::ffi::mesh_type_catalog())),
      m_service(panta::ffi::project_service_new()) {
    const auto material = panta::ffi::default_material();
    if (material.error.code.empty()) {
        m_defaultMaterial = material_definition(material.value);
    } else {
        fail(material.error);
    }
    m_importInteraction = new ImportInteractionController(this, this);
    m_vtuResult = new VtuResultController(this, this);
    connect(this, &ProjectViewModel::activeDocumentChanged, this,
            &ProjectViewModel::refreshPlanSettings);
    connect(this, &ProjectViewModel::projectChanged, this, &ProjectViewModel::refreshPlanSettings);

    // 激活结果由界面从队列拉取。10 ms 轮询仅在存在加载中的文档时运行。
    m_activationPoll.setInterval(10);
    connect(&m_activationPoll, &QTimer::timeout, this, &ProjectViewModel::drain_activations);
    m_metadataConfirmationPoll.setInterval(10);
    connect(&m_metadataConfirmationPoll, &QTimer::timeout, this,
            &ProjectViewModel::finish_metadata_confirmation);
    m_importPreviewPoll.setInterval(10);
    connect(&m_importPreviewPoll, &QTimer::timeout, this, &ProjectViewModel::finish_import_preview);
    m_importPoll.setInterval(10);
    connect(&m_importPoll, &QTimer::timeout, this, &ProjectViewModel::finish_import);
    m_volumePoll.setInterval(20);
    connect(&m_volumePoll, &QTimer::timeout, this, &ProjectViewModel::pollVolumeMesh);
    m_geometryRepairPoll.setInterval(20);
    connect(&m_geometryRepairPoll, &QTimer::timeout, this, &ProjectViewModel::pollGeometryRepair);
    connect(this, &ProjectViewModel::volumeMeshCatalogChanged, this,
            &ProjectViewModel::volumeMeshCatalogErrorChanged);
    connect(this, &ProjectViewModel::activeDocumentChanged, this,
            &ProjectViewModel::volumeMeshCatalogErrorChanged);
    connect(this, &ProjectViewModel::volumeMeshCommitted, this,
            &ProjectViewModel::refreshVolumeMeshCatalog);
    refresh_workspace(true);
}

std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot>
ProjectViewModel::mesh_snapshot() const {
    // 绘制刷新路径只读取这个本地共享快照，不能在这里跨 CXX 调 Rust。
    // Welcome / 空白 / 加载中返回空，由 placeholder_visible 区分欢迎字样与空白。
    if (m_geometryCandidateShown && m_repairCandidateMesh)
        return m_repairCandidateMesh;
    if (m_repairCandidate)
        return m_repairSourceMesh ? m_repairSourceMesh : m_activeMesh;
    if (const auto vtuMesh = m_vtuResult->activeMesh())
        return vtuMesh;
    if (m_volumePreview)
        return m_volumePreview;
    return m_repairSourceMesh ? m_repairSourceMesh : m_activeMesh;
}

QString ProjectViewModel::result_colormap_id() const {
    const auto mesh = m_vtuResult->activeMesh();
    return mesh && mesh->has_scalars() ? QStringLiteral("viridis") : QString{};
}

void ProjectViewModel::startVtuResultWork(std::function<void()> work) {
    native_preview_pool().start(std::move(work));
}

void ProjectViewModel::startVolumeMeshCatalogWork(std::function<void()> work) {
    detail::volume_mesh_catalog_worker_pool().start(std::move(work));
}

void ProjectViewModel::startAssetCapabilitiesWork(std::function<void()> work) {
    detail::asset_capabilities_worker_pool().start(std::move(work));
}

void ProjectViewModel::finishBackgroundWork() {
    native_preview_pool().waitForDone();
    project_worker_pool().waitForDone();
    detail::geometry_repair_worker_pool().waitForDone();
    detail::volume_mesh_catalog_worker_pool().waitForDone();
    detail::asset_capabilities_worker_pool().waitForDone();
}

bool ProjectViewModel::placeholder_visible() const {
    // 占位字样由活动 Welcome 文档决定；全部关闭后视口留白。
    for (const auto& item : m_openDocuments) {
        const auto document = item.toMap();
        if (document.value(QStringLiteral("id")).toString() == m_activeDocumentId) {
            return document.value(QStringLiteral("kind")).toString() == QStringLiteral("welcome");
        }
    }
    return false;
}

const QString& ProjectViewModel::defaultLocation() const { return m_defaultLocation; }

QUrl ProjectViewModel::defaultLocationUrl() const {
    return m_defaultLocation.isEmpty() ? QUrl{} : QUrl::fromLocalFile(m_defaultLocation);
}

const QString& ProjectViewModel::lastCreatedPath() const { return m_lastCreatedPath; }

const QString& ProjectViewModel::error() const { return m_error; }

const QString& ProjectViewModel::errorCode() const { return m_errorCode; }

const QString& ProjectViewModel::errorCategory() const { return m_errorCategory; }

const QString& ProjectViewModel::errorDetail() const { return m_errorDetail; }

QString ProjectViewModel::importFileFilterSource() const {
    return QString::fromUtf8(panta::ffi::import_dialog_filter_source());
}

QString ProjectViewModel::importFileGlobs() const {
    return QString::fromUtf8(panta::ffi::import_file_globs());
}

QString ProjectViewModel::importFilePlaceholderSource() const {
    return QString::fromUtf8(panta::ffi::import_file_placeholder_source());
}

QString ProjectViewModel::importInvalidFileSource() const {
    return QString::fromUtf8(panta::ffi::import_invalid_file_source());
}

const QString& ProjectViewModel::currentPath() const { return m_currentPath; }

const QString& ProjectViewModel::currentName() const { return m_currentName; }

bool ProjectViewModel::dirty() const { return m_dirty; }

const QStringList& ProjectViewModel::importedPartNames() const { return m_importedPartNames; }

QVariantList ProjectViewModel::meshTypes() const { return m_meshTypes; }

QVariantMap ProjectViewModel::defaultMaterial() const { return m_defaultMaterial; }

bool ProjectViewModel::fillSettingsConfirmationPending() const {
    return m_pendingConfirmation == ConfirmationKind::FillSettings;
}

bool ProjectViewModel::gateLocationSettingsConfirmationPending() const {
    return m_pendingConfirmation == ConfirmationKind::GateLocationSettings;
}

bool ProjectViewModel::materialConfirmationPending() const {
    return m_pendingConfirmation == ConfirmationKind::Material;
}

QVariantList ProjectViewModel::analysisSequences() const { return m_analysisSequences; }

QVariantMap ProjectViewModel::planSettings() const { return m_planSettings; }

bool ProjectViewModel::importPreviewPending() const { return m_importPreviewPending; }

bool ProjectViewModel::importPreviewReady() const { return m_importPreviewReady; }

const QString& ProjectViewModel::importPreviewName() const { return m_importPreviewName; }

const QString& ProjectViewModel::importPreviewDimensions() const {
    return m_importPreviewDimensions;
}

quint64 ProjectViewModel::importPreviewTriangleCount() const {
    return m_importPreviewTriangleCount;
}

bool ProjectViewModel::importPending() const { return m_importPending; }

quint64 ProjectViewModel::importRequestId() const { return m_importRequest; }

bool ProjectViewModel::createProject(const QString& rawName, const QString& rawLocation) {
    clearError();
    std::string name;
    std::string location;
    QString conversionError;
    if (!toBoundaryText(rawName.trimmed(), &name, &conversionError) ||
        !toBoundaryText(QDir::cleanPath(QDir::fromNativeSeparators(rawLocation.trimmed())),
                        &location, &conversionError)) {
        return fail(conversionError);
    }
    return beginProjectOperation(
        {panta::ffi::ProjectOperationKind::Create, location, name, 0, {}, {}, {}});
}

void ProjectViewModel::clearError() {
    if (m_error.isEmpty() && m_errorCode.isEmpty() && m_errorCategory.isEmpty() &&
        m_errorDetail.isEmpty()) {
        return;
    }
    m_error.clear();
    m_errorCode.clear();
    m_errorCategory.clear();
    m_errorDetail.clear();
    emit errorChanged();
}

void ProjectViewModel::retranslateError() {
    if (m_errorCode.isEmpty()) {
        return;
    }
    const QString message = translated_project_error(m_errorCode);
    if (m_error == message) {
        return;
    }
    m_error = message;
    emit errorChanged();
}

bool ProjectViewModel::openProject(const QString& path) {
    clearError();
    std::string boundaryPath;
    QString conversionError;
    if (!toBoundaryText(QDir::cleanPath(QDir::fromNativeSeparators(path.trimmed())), &boundaryPath,
                        &conversionError)) {
        return fail(conversionError);
    }
    return beginProjectOperation(
        {panta::ffi::ProjectOperationKind::Open, boundaryPath, {}, 0, {}, {}, {}});
}

bool ProjectViewModel::openProjectUrl(const QUrl& url) {
    const QString path = localPath(url);
    return path.isEmpty() ? fail(QStringLiteral("project.file_not_local")) : openProject(path);
}

QString ProjectViewModel::localPath(const QUrl& url) const {
    return url.isLocalFile() ? url.toLocalFile() : QString{};
}

bool ProjectViewModel::saveProject() {
    clearError();
    return beginProjectOperation({panta::ffi::ProjectOperationKind::Save, {}, {}, 0, {}, {}, {}});
}

bool ProjectViewModel::beginLoadVariableDocument(quint64 expectedGeneration,
                                                 quint64 expectedRevision) {
    clearError();
    return beginVariableDocument({}, false, expectedGeneration, expectedRevision);
}

bool ProjectViewModel::beginSaveVariableDocument(const QString& source, quint64 expectedGeneration,
                                                 quint64 expectedRevision) {
    clearError();
    std::string boundarySource;
    QString conversionError;
    if (!toBoundaryText(source, &boundarySource, &conversionError)) {
        return fail(conversionError);
    }
    return beginVariableDocument(boundarySource, true, expectedGeneration, expectedRevision);
}

void ProjectViewModel::startBackgroundWork(std::function<void()> work) {
    project_worker_pool().start(std::move(work));
}

bool ProjectViewModel::beginVariableDocument(const std::string& source, bool save,
                                             quint64 expectedGeneration, quint64 expectedRevision) {
    using Request = rust::Box<panta::ffi::VariableDocumentRequest>;
    using Completion = rust::Box<panta::ffi::VariableDocumentCompletion>;
    using Watcher = QFutureWatcher<void>;
    const auto input = std::make_shared<std::promise<std::optional<Request>>>();
    const auto ready = std::make_shared<std::future<std::optional<Request>>>(input->get_future());
    // Qt future 只负责通知。后台通过标准库 future 交付拥有式结果，使结果的读取及
    // 析构不依赖预编译 Qt 的内部同步。
    const auto output = std::make_shared<std::promise<std::optional<Completion>>>();
    const auto finished = std::make_shared<QPromise<void>>();
    auto watcher = std::make_unique<Watcher>();
    finished->start();
    watcher->setFuture(finished->future());
    connect(watcher.get(), &Watcher::finished, watcher.get(), &QObject::deleteLater);
    connect(
        watcher.get(), &Watcher::finished, this,
        [this, future = output->get_future(), expectedGeneration]() mutable {
            // Rust 准入被拒绝时等待线程只有退出回执，没有变量结果。
            auto completion = future.get();
            if (!completion) {
                return;
            }
            const auto document = panta::ffi::project_service_finish_variable_document(
                *m_service, std::move(*completion));
            const bool succeeded =
                expectedGeneration == m_variableGeneration && applyVariableDocument(document);
            emit variableDocumentFinished(expectedGeneration, succeeded);
        },
        Qt::QueuedConnection);
    try {
        // 等待任务先入队，再准入可能写盘的 Rust 请求。交接对象不引用 QObject 或服务。
        startBackgroundWork([ready, output, finished] {
            auto request = ready->get();
            std::optional<Completion> completion;
            if (request) {
                completion.emplace(panta::ffi::variable_document_wait(std::move(*request)));
            }
            output->set_value(std::move(completion));
            finished->finish();
        });
    } catch (const std::exception& error) {
        return fail(QStringLiteral("project.io"), QStringLiteral("io"),
                    QString::fromUtf8(error.what()));
    }
    // watcher 归 ViewModel，销毁会撤销回调；后台独立完成，GUI 无需 join。
    watcher.release()->setParent(this);
    auto request = panta::ffi::project_service_begin_variable_document(
        *m_service, static_cast<std::uint64_t>(expectedGeneration),
        static_cast<std::uint64_t>(expectedRevision), source, save);
    if (!panta::ffi::variable_document_request_accepted(*request)) {
        input->set_value(std::nullopt);
        // 拒绝的请求没有后台 receiver，wait 在此只取回结构化准入错误。
        const auto document = panta::ffi::project_service_finish_variable_document(
            *m_service, panta::ffi::variable_document_wait(std::move(request)));
        return applyVariableDocument(document);
    }
    input->set_value(std::move(request));
    return true;
}

bool ProjectViewModel::beginProjectOperation(panta::ffi::ProjectOperationInput input) {
    if (m_projectOperationPending) {
        return fail(QStringLiteral("project.command_invalid"), QStringLiteral("state"),
                    QStringLiteral("project operation pending"));
    }
    using Request = rust::Box<panta::ffi::ProjectOperationRequest>;
    using Completion = rust::Box<panta::ffi::ProjectOperationCompletion>;
    using Watcher = QFutureWatcher<void>;
    const auto gate = std::make_shared<std::promise<std::optional<Request>>>();
    const auto ready = std::make_shared<std::future<std::optional<Request>>>(gate->get_future());
    const auto output = std::make_shared<std::promise<std::optional<Completion>>>();
    const auto finished = std::make_shared<QPromise<void>>();
    auto watcher = std::make_unique<Watcher>();
    finished->start();
    watcher->setFuture(finished->future());
    connect(watcher.get(), &Watcher::finished, watcher.get(), &QObject::deleteLater);
    connect(
        watcher.get(), &Watcher::finished, this,
        [this, future = output->get_future(), kind = input.kind,
         requestedRevision = input.revision]() mutable {
            using enum ffi::ProjectOperationKind;
            auto completion = future.get();
            if (!completion)
                return;
            const auto snapshot =
                panta::ffi::project_service_finish_operation(*m_service, std::move(*completion));
            bool succeeded = applySnapshot(snapshot);
            if (succeeded && (kind == Create || kind == Open)) {
                cancelImportPreview();
                succeeded = refreshImports();
                resetVariableDocument();
                m_pendingVolumePreview.reset();
                m_preparedPartAsset.reset();
                refresh_workspace(true);
                refreshVolumeMeshCatalog();
            } else if (succeeded) {
                refreshPlanSettings();
                if (kind == Save ||
                    (kind == SetAnalysisMeshType && snapshot.value.revision != requestedRevision)) {
                    refreshVolumeMeshCatalog();
                }
            }
            // 先完成本次错误投影，再允许 pendingChanged 接收者准入下一命令。
            if (succeeded)
                clearError();
            m_projectOperationPending = false;
            emit projectOperationPendingChanged();
            if (succeeded) {
                if (kind == Create) {
                    m_lastCreatedPath = m_currentPath;
                    emit projectCreated(m_lastCreatedPath);
                } else if (kind == Open) {
                    emit projectOpened(m_currentPath);
                } else if (kind == Save) {
                    emit projectSaved(m_currentPath);
                }
            }
            emit projectOperationFinished(project_operation_name(kind), succeeded);
        },
        Qt::QueuedConnection);
    try {
        // 等待任务先入队，确保 Rust 持久化命令的终态有消费者。
        startBackgroundWork([ready, output, finished] {
            auto request = ready->get();
            std::optional<Completion> completion;
            if (request) {
                completion.emplace(panta::ffi::project_operation_wait(std::move(*request)));
            }
            output->set_value(std::move(completion));
            finished->finish();
        });
    } catch (const std::exception& error) {
        return fail(QStringLiteral("project.io"), QStringLiteral("io"),
                    QString::fromUtf8(error.what()));
    }
    watcher.release()->setParent(this);
    auto request = panta::ffi::project_service_begin_operation(*m_service, std::move(input));
    if (!panta::ffi::project_operation_accepted(*request)) {
        gate->set_value(std::nullopt);
        return applySnapshot(panta::ffi::project_service_finish_operation(
            *m_service, panta::ffi::project_operation_wait(std::move(request))));
    }
    m_projectOperationPending = true;
    gate->set_value(std::move(request));
    emit projectOperationPendingChanged();
    return true;
}

bool ProjectViewModel::renameProject(const QString& name) {
    clearError();
    std::string boundaryName;
    QString conversionError;
    if (!toBoundaryText(name.trimmed(), &boundaryName, &conversionError)) {
        return fail(conversionError);
    }
    const auto snapshot = panta::ffi::project_service_execute(
        *m_service,
        panta::ffi::ProjectCommand{panta::ffi::ProjectCommandKind::Rename, boundaryName});
    return applySnapshot(snapshot);
}

bool ProjectViewModel::fail(const panta::ffi::ProjectDiagnostic& diagnostic) {
    return fail(QString::fromUtf8(diagnostic.code), QString::fromUtf8(diagnostic.category),
                QString::fromUtf8(diagnostic.detail));
}

bool ProjectViewModel::applySnapshot(const panta::ffi::ProjectSnapshotResult& result) {
    return result.error.code.empty() ? applySnapshot(result.value) : fail(result.error);
}

bool ProjectViewModel::applyVariableDocument(const panta::ffi::VariableDocumentResult& result) {
    if (!result.error.code.empty()) {
        if (!m_variableDiagnostics.isEmpty()) {
            m_variableDiagnostics.clear();
            emit variableDocumentChanged();
        }
        return fail(result.error);
    }
    const auto diagnostics = variable_diagnostics(result.diagnostics);
    if (!diagnostics.isEmpty()) {
        m_variableDiagnostics = diagnostics;
        emit variableDocumentChanged();
        const auto first = diagnostics.constFirst().toMap();
        return fail(first.value(QStringLiteral("code")).toString(), QStringLiteral("validation"),
                    first.value(QStringLiteral("message")).toString());
    }
    m_variableSource = QString::fromUtf8(result.source);
    m_variableValues = variable_values(result.values);
    m_variableDiagnostics.clear();
    m_variableGeneration = static_cast<quint64>(result.generation);
    m_variableRevision = static_cast<quint64>(result.revision);
    emit variableDocumentChanged();
    return true;
}

void ProjectViewModel::resetVariableDocument() {
    const auto generation =
        static_cast<quint64>(panta::ffi::project_service_variable_document_generation(*m_service));
    if (m_variableSource.isEmpty() && m_variableValues.isEmpty() &&
        m_variableDiagnostics.isEmpty() && m_variableGeneration == generation &&
        m_variableRevision == 0) {
        return;
    }
    m_variableSource.clear();
    m_variableValues.clear();
    m_variableDiagnostics.clear();
    m_variableGeneration = generation;
    m_variableRevision = 0;
    emit variableDocumentChanged();
}

bool ProjectViewModel::fail(const QString& code, const QString& category, const QString& detail) {
    const QString message = translated_project_error(code);
    if (m_errorCode != code || m_error != message || m_errorCategory != category ||
        m_errorDetail != detail) {
        m_errorCode = code;
        m_error = message;
        m_errorCategory = category;
        m_errorDetail = detail;
        emit errorChanged();
    }
    return false;
}

bool ProjectViewModel::applySnapshot(const panta::ffi::ProjectSnapshot& snapshot) {
    const QString path = QString::fromUtf8(snapshot.path);
    const QString name = QString::fromUtf8(snapshot.name);
    const bool changed =
        m_currentPath != path || m_currentName != name || m_dirty != snapshot.dirty;
    m_currentPath = path;
    m_currentName = name;
    m_dirty = snapshot.dirty;
    if (changed) {
        emit projectChanged();
    }
    return true;
}

void ProjectViewModel::applyImports(const rust::Vec<panta::ffi::ProjectImport>& imports) {
    QStringList nextImportedPartNames;
    QStringList nextPartIds;
    for (std::size_t index = 0; index < imports.size(); ++index) {
        const auto& imported = imports[index];
        nextImportedPartNames.append(QString::fromUtf8(imported.display_name));
        nextPartIds.append(QString::fromUtf8(imported.id));
    }

    const bool changed =
        m_importedPartNames != nextImportedPartNames || m_importedPartIds != nextPartIds;
    m_importedPartNames = std::move(nextImportedPartNames);
    m_importedPartIds = std::move(nextPartIds);
    if (m_pendingGeometrySelection &&
        !m_importedPartIds.contains(m_pendingGeometrySelection->part)) {
        ++m_geometrySelectionRequest;
        m_pendingGeometrySelection.reset();
    }
    refreshGeometryRepairCatalog();
    if (changed) {
        emit importsChanged();
    }
}

bool ProjectViewModel::refreshImports() {
    const auto result = panta::ffi::project_service_imports(*m_service);
    if (!result.error.code.empty()) {
        return fail(result.error);
    }
    applyImports(result.value);
    refreshPlanSettings();
    // 网格内容只随文档（激活 / 快照变化）改变：由文档路径负责发射
    // meshChanged，避免与导入激活的发射重复。
    return true;
}

bool ProjectViewModel::toBoundaryText(const QString& text, std::string* out, QString* error) {
    return PathHost::toBoundaryUtf8(text, out, error);
}

const QString& ProjectViewModel::variableSource() const { return m_variableSource; }

QVariantList ProjectViewModel::variableValues() const { return m_variableValues; }

QVariantList ProjectViewModel::variableDiagnostics() const { return m_variableDiagnostics; }

quint64 ProjectViewModel::variableRevision() const { return m_variableRevision; }

quint64 ProjectViewModel::variableGeneration() const { return m_variableGeneration; }

QStringList ProjectViewModel::importedPartIds() const { return m_importedPartIds; }

} // namespace panta::bridge
