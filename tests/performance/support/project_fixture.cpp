// 通过正式工程服务生成性能套件专用的 STL 工程和同源 CAD 对照输入。
#include "project_operation_helpers.hpp"
#include <BRepBndLib.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <DESTEP_Parameters.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <Poly_Triangulation.hxx>
#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QString>
#include <QStringList>
#include <STEPControl_StepModelType.hxx>
#include <STEPControl_Writer.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <algorithm>
#include <array>
#include <bit>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <filesystem>
#include <fstream>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <iomanip>
#include <iostream>
#include <limits>
#include <optional>
#include <project_view_model.hpp>
#include <stdexcept>
#include <string>
#include <vector>

using panta::test::finish_project_operation;
using panta::test::import_stl;

namespace {
void write_u32(std::ofstream& stream, std::uint32_t value) {
    const std::array<char, 4> bytes{static_cast<char>(value), static_cast<char>(value >> 8),
                                    static_cast<char>(value >> 16), static_cast<char>(value >> 24)};
    stream.write(bytes.data(), bytes.size());
}
void write_stl(const QString& path, std::uint32_t triangles) {
    std::ofstream stream(std::filesystem::path(path.toStdU16String()), std::ios::binary);
    stream.exceptions(std::ios::badbit | std::ios::failbit);
    const std::array<char, 80> header{};
    stream.write(header.data(), header.size());
    write_u32(stream, triangles);
    for (std::uint32_t index = 0; index < triangles; ++index) {
        const float x = static_cast<float>(index % 100);
        const auto row = index / 100;
        const float y = static_cast<float>(row);
        for (float value :
             std::array<float, 12>{0, 0, 1, x, y, 0, x + 0.5F, y, 0, x, y + 0.5F, 0}) {
            write_u32(stream, std::bit_cast<std::uint32_t>(value));
        }
        stream.put(0);
        stream.put(0);
    }
}

struct Facet {
    std::array<gp_Pnt, 3> points;
};

using Triangle = std::array<std::array<double, 3>, 3>;

TopoDS_Shape make_cad_pair_shape() {
    // 圆环提供 0.04 mm 截面半径的解析圆角；细盒提供窄平面，宽盒保留锐边。
    const TopoDS_Shape rounded =
        BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(-1.2, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 0.45, 0.04)
            .Shape();
    const TopoDS_Shape narrow =
        BRepPrimAPI_MakeBox(gp_Pnt(-0.125, 0.25, -0.125), 0.03125, 0.75, 0.25).Shape();
    const TopoDS_Shape sharp =
        BRepPrimAPI_MakeBox(gp_Pnt(-2.0, -1.0, -1.0), 4.0, 0.25, 2.0).Shape();
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    builder.Add(compound, rounded);
    builder.Add(compound, narrow);
    builder.Add(compound, sharp);
    return compound;
}

void write_step(const TopoDS_Shape& shape, const std::filesystem::path& path) {
    STEPControl_Writer writer;
    const DESTEP_Parameters parameters;
    const auto path_utf8 = path.u8string();
    if (writer.Transfer(shape, STEPControl_AsIs, parameters) != IFSelect_RetDone ||
        writer.Write(reinterpret_cast<const char*>(path_utf8.c_str())) != IFSelect_RetDone) {
        throw std::runtime_error("OCCT could not write the CAD-pair STEP fixture");
    }
}

std::vector<Facet> tessellate_for_stl(const TopoDS_Shape& shape, double deflection) {
    const BRepMesh_IncrementalMesh mesher(shape, deflection);
    (void)mesher;

    std::vector<Facet> facets;
    for (TopExp_Explorer iterator(shape, TopAbs_FACE); iterator.More(); iterator.Next()) {
        const auto face = TopoDS::Face(iterator.Current());
        TopLoc_Location location;
        const auto& triangulation = BRep_Tool::Triangulation(face, location);
        if (triangulation.IsNull() || triangulation->NbTriangles() == 0) {
            throw std::runtime_error("OCCT produced no STL triangles for a CAD face");
        }
        for (int triangle_index = 1; triangle_index <= triangulation->NbTriangles();
             ++triangle_index) {
            int first = 0;
            int second = 0;
            int third = 0;
            triangulation->Triangle(triangle_index).Get(first, second, third);
            if (face.Orientation() == TopAbs_REVERSED)
                std::swap(second, third);
            facets.push_back({{triangulation->Node(first).Transformed(location.Transformation()),
                               triangulation->Node(second).Transformed(location.Transformation()),
                               triangulation->Node(third).Transformed(location.Transformation())}});
        }
    }
    return facets;
}

double torus_radial_distance(const std::array<double, 3>& point) {
    constexpr double center_x = -1.2;
    constexpr double center_y = 0.0;
    constexpr double major_radius = 0.45;
    constexpr double minor_radius = 0.04;
    const double radial = std::hypot(point[0] - center_x, point[1] - center_y);
    return std::abs(std::hypot(radial - major_radius, point[2]) - minor_radius);
}

void write_binary_stl(const std::filesystem::path& path, const std::vector<Facet>& facets) {
    if (facets.size() > std::numeric_limits<std::uint32_t>::max())
        throw std::runtime_error("CAD-pair STL has too many triangles");
    std::ofstream stream(path, std::ios::binary);
    stream.exceptions(std::ios::badbit | std::ios::failbit);
    std::array<char, 80> header{};
    constexpr char label[] = "Panta Task-203 same-source coarse OCCT tessellation; units mm";
    std::copy_n(label, std::min(sizeof(label) - 1, header.size()), header.begin());
    stream.write(header.data(), header.size());
    write_u32(stream, static_cast<std::uint32_t>(facets.size()));
    for (const auto& facet : facets) {
        const gp_Vec normal(gp_Vec(facet.points[0], facet.points[1])
                                .Crossed(gp_Vec(facet.points[0], facet.points[2])));
        const gp_Vec unit_normal = normal.SquareMagnitude() > 0.0 ? normal.Normalized() : gp_Vec();
        const std::array<float, 12> values{
            static_cast<float>(unit_normal.X()),     static_cast<float>(unit_normal.Y()),
            static_cast<float>(unit_normal.Z()),     static_cast<float>(facet.points[0].X()),
            static_cast<float>(facet.points[0].Y()), static_cast<float>(facet.points[0].Z()),
            static_cast<float>(facet.points[1].X()), static_cast<float>(facet.points[1].Y()),
            static_cast<float>(facet.points[1].Z()), static_cast<float>(facet.points[2].X()),
            static_cast<float>(facet.points[2].Y()), static_cast<float>(facet.points[2].Z())};
        for (const auto value : values)
            write_u32(stream, std::bit_cast<std::uint32_t>(value));
        stream.put(0);
        stream.put(0);
    }
}

struct FaceRegion {
    const char* id;
    int axis;
    double coordinate;
    std::array<double, 3> minimum;
    std::array<double, 3> maximum;
};

const std::array<FaceRegion, 12>& planar_faces() {
    static const std::array<FaceRegion, 12> faces{{
        {"narrow.x_min", 0, -0.125, {-0.125, 0.25, -0.125}, {-0.125, 1.0, 0.125}},
        {"narrow.x_max", 0, -0.09375, {-0.09375, 0.25, -0.125}, {-0.09375, 1.0, 0.125}},
        {"narrow.y_min", 1, 0.25, {-0.125, 0.25, -0.125}, {-0.09375, 0.25, 0.125}},
        {"narrow.y_max", 1, 1.0, {-0.125, 1.0, -0.125}, {-0.09375, 1.0, 0.125}},
        {"narrow.z_min", 2, -0.125, {-0.125, 0.25, -0.125}, {-0.09375, 1.0, -0.125}},
        {"narrow.z_max", 2, 0.125, {-0.125, 0.25, 0.125}, {-0.09375, 1.0, 0.125}},
        {"sharp.x_min", 0, -2.0, {-2.0, -1.0, -1.0}, {-2.0, -0.75, 1.0}},
        {"sharp.x_max", 0, 2.0, {2.0, -1.0, -1.0}, {2.0, -0.75, 1.0}},
        {"sharp.y_min", 1, -1.0, {-2.0, -1.0, -1.0}, {2.0, -1.0, 1.0}},
        {"sharp.y_max", 1, -0.75, {-2.0, -0.75, -1.0}, {2.0, -0.75, 1.0}},
        {"sharp.z_min", 2, -1.0, {-2.0, -1.0, -1.0}, {2.0, -0.75, -1.0}},
        {"sharp.z_max", 2, 1.0, {-2.0, -1.0, 1.0}, {2.0, -0.75, 1.0}},
    }};
    return faces;
}

bool triangle_on_face(const Triangle& triangle, const FaceRegion& face) {
    constexpr double tolerance = 2e-5;
    for (const auto& point : triangle) {
        if (std::abs(point[face.axis] - face.coordinate) > tolerance)
            return false;
        for (std::size_t axis = 0; axis < point.size(); ++axis) {
            if (static_cast<int>(axis) == face.axis)
                continue;
            if (point[axis] < face.minimum[axis] - tolerance ||
                point[axis] > face.maximum[axis] + tolerance)
                return false;
        }
    }
    return true;
}

struct MeshMetrics {
    std::optional<double> torus_edge_error;
    std::array<bool, 13> covered{};
    std::array<double, 6> bounds{
        std::numeric_limits<double>::infinity(),  std::numeric_limits<double>::infinity(),
        std::numeric_limits<double>::infinity(),  -std::numeric_limits<double>::infinity(),
        -std::numeric_limits<double>::infinity(), -std::numeric_limits<double>::infinity()};
};

MeshMetrics analyze_triangles(const std::vector<Triangle>& triangles) {
    constexpr double torus_vertex_tolerance = 2e-5;
    MeshMetrics metrics;
    double maximum_error = 0.0;
    std::uint64_t torus_edges = 0;
    const auto& planes = planar_faces();
    for (const auto& triangle : triangles) {
        for (const auto& point : triangle) {
            for (std::size_t axis = 0; axis < point.size(); ++axis) {
                metrics.bounds[axis] = std::min(metrics.bounds[axis], point[axis]);
                metrics.bounds[axis + 3] = std::max(metrics.bounds[axis + 3], point[axis]);
            }
        }
        const bool on_torus = std::all_of(triangle.begin(), triangle.end(), [](const auto& point) {
            return torus_radial_distance(point) < torus_vertex_tolerance && point[0] >= -1.70 &&
                   point[0] <= -0.70 && point[1] >= -0.50 && point[1] <= 0.50 &&
                   point[2] >= -0.05 && point[2] <= 0.05;
        });
        if (on_torus) {
            metrics.covered[0] = true;
            for (std::size_t edge = 0; edge < triangle.size(); ++edge) {
                const auto& first = triangle[edge];
                const auto& second = triangle[(edge + 1) % triangle.size()];
                const std::array<double, 3> midpoint{(first[0] + second[0]) / 2.0,
                                                     (first[1] + second[1]) / 2.0,
                                                     (first[2] + second[2]) / 2.0};
                maximum_error = std::max(maximum_error, torus_radial_distance(midpoint));
                ++torus_edges;
            }
        }
        for (std::size_t face = 0; face < planes.size(); ++face)
            metrics.covered[face + 1] =
                metrics.covered[face + 1] || triangle_on_face(triangle, planes[face]);
    }
    if (torus_edges > 0)
        metrics.torus_edge_error = maximum_error;
    return metrics;
}

void report_mesh_metrics(const char* format, const std::vector<Triangle>& triangles,
                         const MeshMetrics& metrics) {
    const auto covered =
        static_cast<std::size_t>(std::count(metrics.covered.begin(), metrics.covered.end(), true));
    if (covered != metrics.covered.size())
        throw std::runtime_error(std::string(format) +
                                 " triangle mesh misses an analytic CAD face");
    std::cout << "cad_mesh format=" << format << " triangles=" << triangles.size()
              << " cad_face_coverage=" << covered << '/' << metrics.covered.size()
              << " coverage_ids=torus,narrow.x_min,narrow.x_max,narrow.y_min,narrow.y_max,"
                 "narrow.z_min,narrow.z_max,sharp.x_min,sharp.x_max,sharp.y_min,"
                 "sharp.y_max,sharp.z_min,sharp.z_max"
              << " torus_edge_midpoint_radial_error_mm=";
    if (metrics.torus_edge_error)
        std::cout << *metrics.torus_edge_error;
    else
        std::cout << "unavailable";
    std::cout << " bbox_min_mm=" << metrics.bounds[0] << ',' << metrics.bounds[1] << ','
              << metrics.bounds[2] << " bbox_max_mm=" << metrics.bounds[3] << ','
              << metrics.bounds[4] << ',' << metrics.bounds[5] << '\n';
}

void assert_same_render_bounds(const MeshMetrics& step, const MeshMetrics& stl) {
    constexpr std::array<double, 6> expected{-2.0, -1.0, -1.0, 2.0, 1.0, 1.0};
    constexpr double tolerance = 1e-6;
    for (std::size_t index = 0; index < expected.size(); ++index) {
        if (std::abs(step.bounds[index] - expected[index]) > tolerance ||
            std::abs(stl.bounds[index] - expected[index]) > tolerance ||
            std::abs(step.bounds[index] - stl.bounds[index]) > tolerance) {
            throw std::runtime_error("STEP and STL meshes do not have identical fit bounds");
        }
    }
}

struct AdapterImportReport {
    quint64 preview_triangles = 0;
    QString dimensions;
    std::vector<Triangle> triangles;
};

bool import_pair_asset(panta::bridge::ProjectViewModel& project, const QString& path,
                       AdapterImportReport& report) {
    if (!panta::test::prepare_stl_import(project, path, 60000))
        return false;
    report.preview_triangles = project.importPreviewTriangleCount();
    report.dimensions = project.importPreviewDimensions();
    if (!panta::test::commit_stl_import(project, path, QStringLiteral("millimeters"), false, 60000))
        return false;
    const auto imported_ids = project.importedPartIds();
    if (imported_ids.isEmpty())
        return false;
    project.openImportRecord(imported_ids.back());
    const auto document_id = project.activeDocumentId();
    if (document_id.isEmpty() || !panta::test::wait_for_active_mesh(project, document_id, 60000))
        return false;
    const auto snapshot = project.mesh_snapshot();
    if (snapshot == nullptr)
        return false;
    if (snapshot->geometry != nullptr && !snapshot->geometry->triangles.empty()) {
        report.triangles.reserve(snapshot->geometry->triangles.size());
        for (const auto& indices : snapshot->geometry->triangles) {
            report.triangles.push_back({snapshot->geometry->points.at(indices[0]),
                                        snapshot->geometry->points.at(indices[1]),
                                        snapshot->geometry->points.at(indices[2])});
        }
    } else {
        if (snapshot->vertices.empty() || snapshot->vertices.size() % 3 != 0)
            return false;
        report.triangles.reserve(snapshot->vertices.size() / 3);
        for (std::size_t index = 0; index < snapshot->vertices.size(); index += 3)
            report.triangles.push_back({snapshot->vertices[index], snapshot->vertices[index + 1],
                                        snapshot->vertices[index + 2]});
    }
    return report.preview_triangles == report.triangles.size();
}

void generate_cad_pair(const QString& output_directory) {
    const QDir output(output_directory);
    if (output.exists())
        throw std::invalid_argument("Fixture directory must not exist");
    if (!QDir().mkpath(output.path()))
        throw std::runtime_error("Cannot create fixture directory");

    try {
        const auto geometry = make_cad_pair_shape();
        Bnd_Box bounds;
        BRepBndLib::Add(geometry, bounds);
        double xmin = 0.0, ymin = 0.0, zmin = 0.0, xmax = 0.0, ymax = 0.0, zmax = 0.0;
        bounds.Get(xmin, ymin, zmin, xmax, ymax, zmax);
        const double diagonal =
            std::sqrt((xmax - xmin) * (xmax - xmin) + (ymax - ymin) * (ymax - ymin) +
                      (zmax - zmin) * (zmax - zmin));
        constexpr double deflection_ratio = 0.001;
        const double deflection = diagonal * deflection_ratio;
        const auto step_path =
            std::filesystem::path(output.filePath(QStringLiteral("source.step")).toStdU16String());
        const auto stl_path = std::filesystem::path(
            output.filePath(QStringLiteral("legacy_coarse.stl")).toStdU16String());
        write_step(geometry, step_path);
        const auto facets = tessellate_for_stl(geometry, deflection);
        write_binary_stl(stl_path, facets);
        std::cout << std::fixed << std::setprecision(9)
                  << "cad_fixture units=mm torus_center=-1.2,0,0 major_radius=0.45"
                     " minor_radius=0.04 narrow_width=0.03125 sharp_bbox_min=-2,-1,-1"
                     " sharp_bbox_max=2,-0.75,1 fit_bbox_min=-2,-1,-1"
                     " fit_bbox_max=2,1,1 stl_deflection_target_mm="
                  << deflection << " stl_angle_default_rad=0.5 stl_minor_circle_sagitta_mm="
                  << 0.04 * (1.0 - std::cos(0.5 / 2.0))
                  << " stl_outer_sweep_sagitta_mm=" << 0.49 * (1.0 - std::cos(0.5 / 2.0)) << '\n';

        panta::bridge::ProjectViewModel step_project;
        AdapterImportReport step_import_report;
        const QString step_root = output.filePath(QStringLiteral("step-project"));
        if (!QDir().mkpath(step_root))
            throw std::runtime_error("Cannot create STEP project directory");
        if (!finish_project_operation(
                step_project, step_project.createProject(QStringLiteral("Benchmark"), step_root)) ||
            !import_pair_asset(step_project, QString::fromStdU16String(step_path.u16string()),
                               step_import_report) ||
            !finish_project_operation(step_project, step_project.saveProject())) {
            throw std::runtime_error(step_project.error().toStdString());
        }
        const auto step_metrics = analyze_triangles(step_import_report.triangles);
        report_mesh_metrics("STEP", step_import_report.triangles, step_metrics);
        std::cout << "cad_pair_adapter format=STEP project="
                  << step_project.currentPath().toStdString()
                  << " preview_triangles=" << step_import_report.preview_triangles
                  << " dimensions_mm=" << step_import_report.dimensions.toStdString() << '\n';

        panta::bridge::ProjectViewModel stl_project;
        AdapterImportReport stl_import_report;
        const QString stl_root = output.filePath(QStringLiteral("stl-project"));
        if (!QDir().mkpath(stl_root))
            throw std::runtime_error("Cannot create STL project directory");
        if (!finish_project_operation(
                stl_project, stl_project.createProject(QStringLiteral("Benchmark"), stl_root)) ||
            !import_pair_asset(stl_project, QString::fromStdU16String(stl_path.u16string()),
                               stl_import_report) ||
            !finish_project_operation(stl_project, stl_project.saveProject())) {
            throw std::runtime_error(stl_project.error().toStdString());
        }
        if (stl_import_report.triangles.size() != facets.size())
            throw std::runtime_error("STL project preview differs from source triangle count");
        const auto stl_metrics = analyze_triangles(stl_import_report.triangles);
        report_mesh_metrics("STL", stl_import_report.triangles, stl_metrics);
        assert_same_render_bounds(step_metrics, stl_metrics);
        std::cout << "cad_pair_adapter format=STL project="
                  << stl_project.currentPath().toStdString()
                  << " preview_triangles=" << stl_import_report.preview_triangles
                  << " dimensions_mm=" << stl_import_report.dimensions.toStdString() << '\n';

        panta::bridge::ProjectViewModel combined_project;
        AdapterImportReport combined_step_report;
        AdapterImportReport combined_stl_report;
        const QString combined_root = output.filePath(QStringLiteral("combined-project"));
        if (!QDir().mkpath(combined_root))
            throw std::runtime_error("Cannot create combined project directory");
        if (!finish_project_operation(
                combined_project,
                combined_project.createProject(QStringLiteral("Benchmark"), combined_root)) ||
            !import_pair_asset(combined_project, QString::fromStdU16String(step_path.u16string()),
                               combined_step_report) ||
            !import_pair_asset(combined_project, QString::fromStdU16String(stl_path.u16string()),
                               combined_stl_report) ||
            !finish_project_operation(combined_project, combined_project.saveProject())) {
            throw std::runtime_error(combined_project.error().toStdString());
        }
        std::cout << "cad_pair_adapter format=STEP+STL project="
                  << combined_project.currentPath().toStdString()
                  << " step_preview_triangles=" << combined_step_report.preview_triangles
                  << " stl_preview_triangles=" << combined_stl_report.preview_triangles << '\n';
    } catch (const Standard_Failure& error) {
        throw std::runtime_error(std::string("OCCT fixture generation failed: ") + error.what());
    }
}
} // namespace
int main(int argc, char* argv[]) try {
    QCoreApplication application(argc, argv);
    const auto arguments = application.arguments();
    if (arguments.size() == 3 && arguments[1] == QStringLiteral("--cad-pair")) {
        generate_cad_pair(arguments[2]);
        return 0;
    }
    if (arguments.size() < 2) {
        throw std::invalid_argument(
            "usage: panta_performance_fixture <new-directory> [representative.stl ...]");
    }
    const QDir directory(arguments[1]);
    if (directory.exists()) {
        throw std::invalid_argument("Fixture directory must not exist");
    }
    if (!QDir().mkpath(directory.path())) {
        throw std::runtime_error("Cannot create fixture directory");
    }
    panta::bridge::ProjectViewModel project;
    if (!finish_project_operation(project, project.createProject(QStringLiteral("Benchmark"),
                                                                 directory.absolutePath()))) {
        throw std::runtime_error(project.error().toStdString());
    }
    for (std::uint32_t triangles : {10'000U, 20'000U}) {
        const auto path = directory.filePath(QStringLiteral("triangles_%1.stl").arg(triangles));
        write_stl(path, triangles);
        if (!import_stl(project, path, QStringLiteral("millimeters"), false, 60000)) {
            throw std::runtime_error(project.error().toStdString());
        }
    }
    for (qsizetype index = 2; index < arguments.size(); ++index) {
        const auto& path = arguments[index];
        if (!QFileInfo::exists(path) || !QFileInfo(path).isFile()) {
            throw std::invalid_argument("Representative STL file does not exist: " +
                                        path.toStdString());
        }
        if (!import_stl(project, path, QStringLiteral("millimeters"), false, 60000)) {
            throw std::runtime_error(project.error().toStdString());
        }
    }
    if (!finish_project_operation(project, project.saveProject())) {
        throw std::runtime_error(project.error().toStdString());
    }
    std::cout << "fixture=" << project.currentPath().toStdString()
              << " source=synthetic_planar_triangles";
    for (qsizetype index = 2; index < arguments.size(); ++index) {
        std::cout << ',' << arguments[index].toStdString();
    }
    std::cout << " units=millimeters triangles=10000,20000\n";
    return 0;
} catch (const std::exception& error) {
    std::cerr << "fixture: " << error.what() << '\n';
    return 1;
}
