// 文档会话持有图层开关，场景从活动资产读取其显示设定。
#include "project_view_model.hpp"
#include <QCoreApplication>
#include <QString>
#include <QVariantList>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtmetamacros.h>
#include <algorithm>
#include <cstddef>
#include <panta/visualization/mesh_source.hpp>
#include <utility>
#include <vector>

namespace panta::bridge {

QString ProjectViewModel::layerSettingsKey(const DisplayScene& scene) const {
    if (scene.kind == SceneKind::Model) {
        if (m_geometryCandidateShown && scene.mesh == m_repairCandidateMesh)
            return QStringLiteral("geometry-candidate");
        if (m_geometryOrdinal > 0)
            return QStringLiteral("geometry:") + QString::number(m_geometryOrdinal);
    }
    const auto mesh = scene.analysisMeshKey();
    return mesh.isEmpty() ? QStringLiteral("source") : QStringLiteral("mesh:") + mesh;
}

const ProjectViewModel::LayerSettings*
ProjectViewModel::layerSettings(const DisplayScene& scene) const {
    const auto document = m_documentLayerSettings.constFind(m_activeDocumentId);
    if (document == m_documentLayerSettings.cend())
        return nullptr;
    const auto settings = document->constFind(layerSettingsKey(scene));
    return settings == document->cend() ? nullptr : &settings.value();
}

bool ProjectViewModel::mesh_edges_visible(const visualization::SurfaceMeshSnapshot& mesh) const {
    if (!mesh.mesh_edges_available)
        return false;
    const auto* settings = layerSettings(display_scene());
    return !settings || settings->edgesVisible;
}

bool ProjectViewModel::mesh_visible(const visualization::SurfaceMeshSnapshot&) const {
    const auto* settings = layerSettings(display_scene());
    return !settings || settings->visible;
}

std::vector<std::size_t>
ProjectViewModel::hidden_mesh_layers(const visualization::SurfaceMeshSnapshot& mesh) const {
    if (mesh.layers.empty())
        return {};
    const auto* settings = layerSettings(display_scene());
    if (!settings)
        return {};
    return {settings->hiddenLayers.cbegin(), settings->hiddenLayers.cend()};
}

void ProjectViewModel::refreshViewportLayers() {
    const auto scene = display_scene();
    ViewportLayerInputs current{.project = m_currentPath,
                                .document = m_activeDocumentId,
                                .assetKey = viewportAssetKey(scene),
                                .settingsKey = layerSettingsKey(scene)};
    if (scene.mesh) {
        current.hasEdges = scene.mesh->mesh_edges_available;
        current.bodyNames.reserve(scene.mesh->layers.size());
        for (const auto& layer : scene.mesh->layers)
            current.bodyNames.push_back(layer.name);
        if (const auto* settings = layerSettings(scene))
            current.settings = *settings;
    }
    if (m_viewportLayerInputs == current)
        return;
    m_viewportLayerInputs = std::move(current);
    emit viewportLayersChanged();
}

QVariantList ProjectViewModel::viewportLayers() const {
    const auto scene = display_scene();
    if (!scene.mesh)
        return {};
    const auto& layers = scene.mesh->layers;
    const auto* settings = layerSettings(scene);
    const auto row = [](int id, const QString& name, bool visible, bool hasMesh, bool meshVisible) {
        return QVariantMap{{QStringLiteral("id"), id},
                           {QStringLiteral("name"), name},
                           {QStringLiteral("visible"), visible},
                           {QStringLiteral("hasMesh"), hasMesh},
                           {QStringLiteral("meshVisible"), meshVisible}};
    };
    const bool hasSourceNames = std::ranges::any_of(
        layers, [](const visualization::SurfaceLayer& layer) { return !layer.name.isEmpty(); });
    QVariantList rows;
    for (std::size_t index = 0; index < layers.size(); ++index) {
        const auto id = static_cast<int>(index);
        QString name = layers[index].name;
        if (name.isEmpty()) {
            name = hasSourceNames
                       ? QCoreApplication::translate("LayerPanelTitle", "Unassigned")
                       : QCoreApplication::translate("LayerPanelTitle", "Body %1").arg(id + 1);
        }
        rows.push_back(
            row(id, name, !settings || !settings->hiddenLayers.contains(index), false, false));
    }
    const bool hasMesh = scene.mesh->mesh_edges_available;
    if (layers.empty() || hasMesh) {
        const auto name = hasMesh ? viewportMeshLabel(scene)
                                  : QCoreApplication::translate("LayerPanelTitle", "Geometry");
        rows.push_back(row(-1, name, !settings || settings->visible, hasMesh,
                           hasMesh && (!settings || settings->edgesVisible)));
    }
    return rows;
}

void ProjectViewModel::setViewportLayerVisible(int layer, bool visible) {
    const auto scene = display_scene();
    if (!scene.mesh || layer < -1)
        return;
    if (layer == -1) {
        if ((!scene.mesh->layers.empty() && !scene.mesh->mesh_edges_available) ||
            mesh_visible(*scene.mesh) == visible)
            return;
        m_documentLayerSettings[m_activeDocumentId][layerSettingsKey(scene)].visible = visible;
    } else {
        const auto index = static_cast<std::size_t>(layer);
        if (index >= scene.mesh->layers.size())
            return;
        const auto* settings = layerSettings(scene);
        if ((!settings || !settings->hiddenLayers.contains(index)) == visible)
            return;
        auto& hidden =
            m_documentLayerSettings[m_activeDocumentId][layerSettingsKey(scene)].hiddenLayers;
        if (visible)
            hidden.remove(index);
        else
            hidden.insert(index);
    }
    emit meshChanged();
}

void ProjectViewModel::setViewportLayerMeshVisible(int layer, bool visible) {
    const auto scene = display_scene();
    if (!scene.mesh || layer != -1 || !scene.mesh->mesh_edges_available ||
        mesh_edges_visible(*scene.mesh) == visible)
        return;
    m_documentLayerSettings[m_activeDocumentId][layerSettingsKey(scene)].edgesVisible = visible;
    emit meshChanged();
}

QString ProjectViewModel::viewportMeshLabel(const DisplayScene& scene) const {
    if (scene.meshAsset.isEmpty() || scene.meshReusesSource)
        return QCoreApplication::translate("MeshWorkspace", "Imported mesh");
    return analysisSceneMeshRow(scene.meshAsset)
        .value(QStringLiteral("name"),
               QCoreApplication::translate("VolumeMeshRevision", "Solid 3D mesh"))
        .toString();
}

QVariantMap ProjectViewModel::analysisSceneMeshRow(const QString& asset) const {
    if (asset.isEmpty())
        return {};
    for (const auto& entry : volumeMeshRows()) {
        const auto mesh = entry.toMap();
        if (mesh.value(QStringLiteral("asset")).toString() == asset)
            return mesh;
    }
    return {};
}

} // namespace panta::bridge
