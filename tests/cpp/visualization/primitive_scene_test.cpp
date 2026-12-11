// 私有场景构建的 CPU 回归；不创建图形 surface 或提交 GPU 帧。
#include "scene/primitive_scene.hpp"
#include "scene/surface_mesh.hpp"
#include <QByteArray>
#include <QColor>
#include <QFile>
#include <QIODevice>
#include <QObject>
#include <QString>
#include <QTemporaryDir>
#include <QtCore/qtmetamacros.h>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <limits>
#include <memory>
#include <panta/visualization/mesh_source.hpp>
#include <panta/visualization/result_colormap.hpp>
#include <panta/vtk_io/result_surface.hpp>
#include <stdexcept>
#include <utility>
#include <vtkAbstractMapper.h>
#include <vtkActor.h>
#include <vtkCamera.h>
#include <vtkCellArray.h>
#include <vtkCellData.h>
#include <vtkCellPicker.h>
#include <vtkCleanPolyData.h>
#include <vtkDataArray.h>
#include <vtkLookupTable.h>
#include <vtkMapper.h>
#include <vtkNew.h>
#include <vtkPointData.h>
#include <vtkPolyData.h>
#include <vtkPolyDataMapper.h>
#include <vtkPolyDataNormals.h>
#include <vtkProperty.h>
#include <vtkType.h>
#include <vtkUnsignedCharArray.h>
#include <vtkWeakPointer.h>
#include <vtkWebGPURenderer.h>

namespace {

constexpr auto fixture_source_limit = std::uint64_t{64} * 1024;

QByteArray fill_frame() {
    return R"(<VTKFile type="UnstructuredGrid" version="0.1" byte_order="LittleEndian">
<UnstructuredGrid><Piece NumberOfPoints="5" NumberOfCells="2">
<CellData>
<DataArray type="Float64" Name="fill_fraction" format="ascii">0.25 0.75</DataArray>
<DataArray type="Float64" Name="pressure_gauge_Pa" format="ascii">1000000 3000000</DataArray>
<DataArray type="Float64" Name="temperature_K" format="ascii">293.15 333.15</DataArray>
</CellData>
<Points><DataArray type="Float64" NumberOfComponents="3" format="ascii">0 0 0 0.01 0 0 0 0.01 0 0 0 0.01 0 0 -0.01</DataArray></Points>
<Cells>
<DataArray type="Int32" Name="connectivity" format="ascii">0 1 2 3 0 2 1 4</DataArray>
<DataArray type="Int32" Name="offsets" format="ascii">4 8</DataArray>
<DataArray type="UInt8" Name="types" format="ascii">10 10</DataArray>
</Cells></Piece></UnstructuredGrid></VTKFile>)";
}

} // namespace

class PrimitiveSceneTest final : public QObject {
    Q_OBJECT
  private slots:
    void filters_layer_triangles_and_preserves_unassigned_faces() {
        using namespace panta::visualization;
        SurfaceMeshSnapshot mesh;
        auto geometry = std::make_shared<SurfaceMeshGeometry>();
        for (std::uint32_t index = 0; index < 15; ++index) {
            geometry->points.push_back({static_cast<double>(index), 0.0, 0.0});
        }
        for (std::uint32_t face = 0; face < 5; ++face) {
            const auto first = face * 3;
            geometry->triangles.push_back({first, first + 1, first + 2});
        }
        mesh.geometry = geometry;
        mesh.layers = {
            {QStringLiteral("cavity"), {{0, 2}}},
            {QStringLiteral("runner"), {{1, 3}}},
            {QStringLiteral("cooling"), {{4, 5}}},
        };

        const auto base = make_surface_poly_data(mesh);
        const std::array one_hidden{std::size_t{0}};
        const std::array two_hidden{std::size_t{0}, std::size_t{1}};
        const std::array all_hidden{std::size_t{0}, std::size_t{1}, std::size_t{2}};
        const auto one_layer_hidden = filter_surface_layers(*base, mesh, one_hidden);
        QVERIFY(one_layer_hidden->GetPoints() == base->GetPoints());
        QCOMPARE(one_layer_hidden->GetNumberOfPolys(), vtkIdType{4});
        QCOMPARE(one_layer_hidden->GetCellData()->GetNormals()->GetNumberOfTuples(), vtkIdType{4});
        vtkIdType size = 0;
        const vtkIdType* points = nullptr;
        one_layer_hidden->GetPolys()->GetCellAtId(0, size, points);
        QCOMPARE(points[0] / 3, vtkIdType{1});

        const auto two_layers_hidden = filter_surface_layers(*base, mesh, two_hidden);
        QCOMPARE(two_layers_hidden->GetNumberOfPolys(), vtkIdType{2});
        two_layers_hidden->GetPolys()->GetCellAtId(0, size, points);
        QCOMPARE(points[0] / 3, vtkIdType{3});
        two_layers_hidden->GetPolys()->GetCellAtId(1, size, points);
        QCOMPARE(points[0] / 3, vtkIdType{4});

        const auto all_layers_hidden = filter_surface_layers(*base, mesh, all_hidden);
        QCOMPARE(all_layers_hidden->GetNumberOfPolys(), vtkIdType{1});
        all_layers_hidden->GetPolys()->GetCellAtId(0, size, points);
        QCOMPARE(points[0] / 3, vtkIdType{3});
        QCOMPARE(base->GetNumberOfPolys(), vtkIdType{5});
    }

    void replaces_geometry_and_preserves_styles() {
        vtkNew<vtkActor> actor;
        panta::visualization::replace_primitive_geometry(actor, nullptr, {}, true, {});
        vtkWeakPointer<vtkMapper> previous = actor->GetMapper();
        QVERIFY(previous != nullptr);
        QVERIFY(previous->GetScalarVisibility());
        QCOMPARE(actor->GetOrientation()[0], 16.0);
        QCOMPARE(actor->GetProperty()->GetAmbient(), 0.22);
        const auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->vertices = {{{0, 0, 0}}, {{10, 0, 0}}, {{0, 20, 0}}};
        panta::visualization::replace_primitive_geometry(actor, nullptr, mesh, true, {});
        QVERIFY(previous == nullptr);
        QVERIFY(!actor->GetMapper()->GetScalarVisibility());
        for (int axis = 0; axis < 3; ++axis) {
            QCOMPARE(actor->GetOrientation()[axis], 0.0);
        }
        QCOMPARE(actor->GetProperty()->GetColor()[0], 0.72);
        QCOMPARE(actor->GetProperty()->GetSpecularPower(), 28.0);
        double bounds[6];
        actor->GetBounds(bounds);
        QCOMPARE(bounds[1], 10.0);
        QCOMPARE(bounds[3], 20.0);
        previous = actor->GetMapper();
        panta::visualization::replace_primitive_geometry(actor, nullptr, {}, false, {});
        QVERIFY(previous == nullptr);
        QVERIFY(actor->GetMapper() == nullptr);
        panta::visualization::replace_primitive_geometry(actor, nullptr, {}, true, {});
        QVERIFY(actor->GetMapper() != nullptr);
        QCOMPARE(actor->GetOrientation()[1], -18.0);
    }
    void updates_indexed_mesh_scalars_without_replacing_geometry() {
        using panta::visualization::SurfaceMeshGeometry;
        using panta::visualization::SurfaceMeshSnapshot;
        auto geometry = std::make_shared<SurfaceMeshGeometry>();
        geometry->points = {{{0, 0, 0}}, {{1, 0, 0}}, {{0, 1, 0}}, {{0, 0, 1}}};
        geometry->triangles = {{{2, 1, 0}}, {{0, 3, 1}}};
        auto points_field = std::make_shared<SurfaceMeshSnapshot>();
        points_field->geometry = geometry;
        constexpr auto nan = std::numeric_limits<double>::quiet_NaN();
        points_field->point_scalars = {4.0, 5.0, nan, 6.0};
        points_field->scalar_range = {4.0, 6.0};

        vtkNew<vtkActor> actor;
        vtkNew<vtkWebGPURenderer> renderer;
        panta::visualization::replace_primitive_geometry(actor, nullptr, points_field, false,
                                                         QStringLiteral("Blues"));
        renderer->AddActor(actor);
        auto* mapper = vtkPolyDataMapper::SafeDownCast(actor->GetMapper());
        QVERIFY(mapper != nullptr);
        auto* data = mapper->GetInput();
        QVERIFY(data != nullptr);
        QCOMPARE(data->GetNumberOfPoints(), vtkIdType{4});
        QCOMPARE(data->GetNumberOfPolys(), vtkIdType{2});
        auto* points = data->GetPoints();
        auto* polygons = data->GetPolys();
        auto* normals = data->GetCellData()->GetNormals();
        QVERIFY(normals != nullptr);
        QVERIFY(data->GetPointData()->GetNormals() == nullptr);
        QCOMPARE(normals->GetNumberOfTuples(), vtkIdType{2});
        QCOMPARE(normals->GetComponent(0, 2), -1.0);
        QCOMPARE(normals->GetComponent(1, 1), 1.0);
        for (vtkIdType cell = 0; cell < data->GetNumberOfPolys(); ++cell) {
            vtkIdType count = 0;
            const vtkIdType* corners = nullptr;
            polygons->GetCellAtId(cell, count, corners);
            QCOMPARE(count, vtkIdType{3});
            for (std::size_t corner = 0; corner < 3; ++corner) {
                QCOMPARE(corners[corner],
                         static_cast<vtkIdType>(geometry->triangles[cell][corner]));
            }
        }
        QCOMPARE(mapper->GetScalarMode(), VTK_SCALAR_MODE_USE_POINT_DATA);
        QVERIFY(mapper->GetInterpolateScalarsBeforeMapping());
        auto* scalars = data->GetPointData()->GetScalars();
        QVERIFY(scalars != nullptr);
        QCOMPARE(scalars->GetNumberOfTuples(), vtkIdType{4});
        QVERIFY(std::isnan(scalars->GetComponent(2, 0)));
        QVERIFY(data->GetCellData()->GetScalars() == nullptr);

        SurfaceMeshSnapshot cells_field;
        cells_field.geometry = geometry;
        cells_field.cell_scalars = {nan, 9.0};
        cells_field.scalar_range = {3.0, 9.0};
        QVERIFY(panta::visualization::update_primitive_scalars(*mapper, cells_field,
                                                               QStringLiteral("viridis")));
        QCOMPARE(actor->GetMapper(), mapper);
        QCOMPARE(mapper->GetInput(), data);
        QCOMPARE(data->GetPoints(), points);
        QCOMPARE(data->GetPolys(), polygons);
        QCOMPARE(data->GetCellData()->GetNormals(), normals);
        QCOMPARE(mapper->GetScalarMode(), VTK_SCALAR_MODE_USE_CELL_DATA);
        QVERIFY(!mapper->GetInterpolateScalarsBeforeMapping());
        QCOMPARE(mapper->GetScalarRange()[0], 3.0);
        QCOMPARE(mapper->GetScalarRange()[1], 9.0);
        QVERIFY(data->GetPointData()->GetScalars() == nullptr);
        scalars = data->GetCellData()->GetScalars();
        QVERIFY(scalars != nullptr);
        QCOMPARE(scalars->GetNumberOfTuples(), vtkIdType{2});
        QVERIFY(std::isnan(scalars->GetComponent(0, 0)));
        QCOMPARE(scalars->GetComponent(1, 0), 9.0);
        auto* colors = mapper->MapScalars(1.0);
        QVERIFY(colors != nullptr);
        QCOMPARE(colors->GetNumberOfTuples(), vtkIdType{2});
        QCOMPARE(colors->GetTypedComponent(0, 0), 191);
        QVERIFY(colors->GetTypedComponent(0, 0) != colors->GetTypedComponent(1, 0));

        vtkNew<vtkCellPicker> picker;
        double origin[]{0.25, 0.25, 2.0};
        double target[]{0.25, 0.25, -2.0};
        QVERIFY(picker->Pick3DPoint(origin, target, renderer));
        QCOMPARE(picker->GetCellId(), vtkIdType{0});
        QCOMPARE(picker->GetPickPosition()[0], 0.25);
        QCOMPARE(picker->GetPickPosition()[1], 0.25);
        QCOMPARE(picker->GetPickPosition()[2], 0.0);

        SurfaceMeshSnapshot without_field;
        without_field.geometry = geometry;
        QVERIFY(panta::visualization::update_primitive_scalars(*mapper, without_field, {}));
        QVERIFY(!mapper->GetScalarVisibility());
        QVERIFY(data->GetPointData()->GetScalars() == nullptr);
        QVERIFY(data->GetCellData()->GetScalars() == nullptr);
        QCOMPARE(mapper->GetInput(), data);
        QCOMPARE(data->GetPoints(), points);
        QCOMPARE(data->GetPolys(), polygons);

        QVERIFY(panta::visualization::update_primitive_scalars(*mapper, *points_field,
                                                               QStringLiteral("viridis")));
        QVERIFY(mapper->GetScalarVisibility());
        QCOMPARE(actor->GetMapper(), mapper);
        QVERIFY(data->GetCellData()->GetScalars() == nullptr);
        QCOMPARE(data->GetCellData()->GetNormals(), normals);
        QCOMPARE(mapper->GetScalarMode(), VTK_SCALAR_MODE_USE_POINT_DATA);
    }
    void interpolates_fill_result_fields_across_shared_edges() {
        QTemporaryDir directory;
        QVERIFY(directory.isValid());
        QFile frame(directory.filePath(QStringLiteral("result.vtu")));
        QVERIFY(frame.open(QIODevice::WriteOnly));
        const auto contents = fill_frame();
        QCOMPARE(frame.write(contents), contents.size());
        frame.close();
        auto fs_path = [](const QString& path) {
            const auto utf8 = path.toUtf8();
            return std::filesystem::path(
                std::u8string_view(reinterpret_cast<const char8_t*>(utf8.constData()),
                                   static_cast<std::size_t>(utf8.size())));
        };
        auto to_snapshot = [](panta::vtk_io::FillResultSurface&& surface) {
            auto geometry = std::make_shared<panta::visualization::SurfaceMeshGeometry>();
            geometry->geometry_id = surface.geometry_id;
            geometry->points = std::move(surface.points);
            geometry->triangles = std::move(surface.triangles);
            auto snapshot = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
            snapshot->geometry = std::move(geometry);
            snapshot->point_scalars = std::move(surface.point_scalars);
            snapshot->scalar_range = surface.scalar_range;
            return snapshot;
        };
        using panta::vtk_io::FillField;
        struct Field {
            FillField name;
            QString colormap;
            double upper;
            double lower;
            double shared;
            std::array<double, 2> range;
        };
        const Field fields[]{
            {FillField::Fraction, QStringLiteral("Blues"), 25.0, 75.0, 50.0, {0.0, 100.0}},
            {FillField::Pressure, QStringLiteral("coolwarm"), 1.0, 3.0, 2.0, {1.0, 3.0}},
            {FillField::Temperature, QStringLiteral("inferno"), 20.0, 60.0, 40.0, {20.0, 60.0}},
        };
        vtkNew<vtkActor> actor;
        std::uint64_t cached_geometry_id = 0;
        for (const auto& field : fields) {
            const auto mesh = to_snapshot(panta::vtk_io::read_result_surface(
                fs_path(frame.fileName()), field.name, fixture_source_limit));
            QVERIFY(mesh->geometry != nullptr);
            QVERIFY(mesh->geometry->geometry_id != 0);
            if (cached_geometry_id == 0) {
                cached_geometry_id = mesh->geometry->geometry_id;
            } else {
                QCOMPARE(mesh->geometry->geometry_id, cached_geometry_id);
            }
            QCOMPARE(mesh->geometry->triangles.size(), std::size_t{6});
            QCOMPARE(mesh->geometry->points.size(), std::size_t{5});
            QCOMPARE(mesh->point_scalars.size(), mesh->geometry->points.size());
            QCOMPARE(mesh->scalar_range[0], field.range[0]);
            QCOMPARE(mesh->scalar_range[1], field.range[1]);
            panta::visualization::replace_primitive_geometry(actor, nullptr, mesh, false,
                                                             field.colormap);
            auto* mapper = vtkPolyDataMapper::SafeDownCast(actor->GetMapper());
            QVERIFY(mapper != nullptr);
            QVERIFY(mapper->GetScalarVisibility());
            QCOMPARE(mapper->GetScalarMode(), VTK_SCALAR_MODE_USE_POINT_DATA);
            QVERIFY(mapper->GetInterpolateScalarsBeforeMapping());
            auto* colors = vtkLookupTable::SafeDownCast(mapper->GetLookupTable());
            QVERIFY(colors != nullptr);
            const auto stops = panta::visualization::result_colormap(field.colormap);
            QCOMPARE(stops.size(), std::size_t{17});
            for (std::size_t i = 0; i < stops.size(); ++i) {
                const auto stop = QColor::fromRgb(stops[i]);
                const auto* rgb = colors->GetTableValue(static_cast<vtkIdType>(i) * 16);
                QCOMPARE(rgb[0], static_cast<double>(stop.red()) / 255.0);
                QCOMPARE(rgb[1], static_cast<double>(stop.green()) / 255.0);
                QCOMPARE(rgb[2], static_cast<double>(stop.blue()) / 255.0);
            }
            QCOMPARE(colors->GetNanColor()[0], 0.75);
            auto* scalars = mapper->GetInput()->GetPointData()->GetScalars();
            QVERIFY(scalars != nullptr);
            QCOMPARE(scalars->GetNumberOfTuples(), vtkIdType{5});
            for (std::size_t index = 0; index < mesh->geometry->points.size(); ++index) {
                const auto z = mesh->geometry->points[index][2];
                double expected = field.shared;
                if (z > 0.0) {
                    expected = field.upper;
                } else if (z < 0.0) {
                    expected = field.lower;
                }
                QCOMPARE(scalars->GetComponent(static_cast<vtkIdType>(index), 0), expected);
            }
        }

        // 单元 0 模拟空气。它仍占据表面，却不会带入升温、压力或填充率色阶。
        QVERIFY(frame.open(QIODevice::WriteOnly | QIODevice::Truncate));
        auto partially_filled = contents;
        partially_filled.replace(">0.25 0.75<", ">0.0 0.75<");
        QCOMPARE(frame.write(partially_filled), partially_filled.size());
        frame.close();
        for (const auto& field : fields) {
            const auto mesh = to_snapshot(panta::vtk_io::read_result_surface(
                fs_path(frame.fileName()), field.name, fixture_source_limit));
            QVERIFY(mesh->geometry != nullptr);
            QVERIFY(mesh->geometry->geometry_id != cached_geometry_id);
            if (field.name != FillField::Fraction) {
                QCOMPARE(mesh->scalar_range, (std::array{field.lower, field.lower}));
            }
            QVERIFY(mesh->geometry != nullptr);
            const auto& geometry = *mesh->geometry;
            QCOMPARE(geometry.triangles.size(), std::size_t{6});
            QCOMPARE(geometry.points.size(), std::size_t{8});
            for (const auto& [a, b, c] : geometry.triangles) {
                const bool dry = geometry.points[a][2] > 0.0 || geometry.points[b][2] > 0.0 ||
                                 geometry.points[c][2] > 0.0;
                for (auto corner : {a, b, c}) {
                    if (dry) {
                        QVERIFY(std::isnan(mesh->point_scalars[corner]));
                    } else {
                        QCOMPARE(mesh->point_scalars[corner], field.lower);
                    }
                }
            }
        }
    }
    void distinguishes_unavailable_fields_from_invalid_fill_frames() {
        using panta::vtk_io::FillField;
        using panta::vtk_io::FillFieldError;
        using panta::vtk_io::read_result_surface;
        using panta::vtk_io::validate_result_surface;
        auto fs_path = [](const QString& path) {
            const auto utf8 = path.toUtf8();
            return std::filesystem::path(
                std::u8string_view(reinterpret_cast<const char8_t*>(utf8.constData()),
                                   static_cast<std::size_t>(utf8.size())));
        };

        QTemporaryDir directory;
        QVERIFY(directory.isValid());
        QFile frame(directory.filePath(QStringLiteral("result.vtu")));
        auto contents = fill_frame();
        contents.replace("Name=\"pressure_gauge_Pa\"", "Name=\"unused_pressure\"");
        QVERIFY(frame.open(QIODevice::WriteOnly));
        QCOMPARE(frame.write(contents), contents.size());
        frame.close();

        validate_result_surface(fs_path(frame.fileName()), fixture_source_limit);
        try {
            validate_result_surface(fs_path(frame.fileName()), 1);
            QFAIL("Frame larger than the supplied limit was accepted.");
        } catch (const std::runtime_error& error) {
            QCOMPARE(QString::fromUtf8(error.what()),
                     QStringLiteral("The result frame cannot be opened."));
        }
        try {
            static_cast<void>(read_result_surface(fs_path(frame.fileName()), FillField::Pressure,
                                                  fixture_source_limit));
            QFAIL("Missing pressure field was accepted.");
        } catch (const FillFieldError& error) {
            QCOMPARE(QString::fromUtf8(error.what()),
                     QStringLiteral("The selected result field is unavailable."));
        }
        QVERIFY(!read_result_surface(fs_path(frame.fileName()), FillField::Temperature,
                                     fixture_source_limit)
                     .points.empty());

        contents.replace("Name=\"fill_fraction\"", "Name=\"unused_fraction\"");
        QVERIFY(frame.open(QIODevice::WriteOnly | QIODevice::Truncate));
        QCOMPARE(frame.write(contents), contents.size());
        frame.close();
        try {
            static_cast<void>(read_result_surface(fs_path(frame.fileName()), FillField::Pressure,
                                                  fixture_source_limit));
            QFAIL("Missing fill fraction was accepted.");
        } catch (const FillFieldError&) {
            QFAIL("Missing fill fraction was classified as an optional field error.");
        } catch (const std::runtime_error& error) {
            QCOMPARE(QString::fromUtf8(error.what()),
                     QStringLiteral("The selected result field is unavailable."));
        }
    }
    void rejects_fill_geometry_overflow_during_validation() {
        QTemporaryDir directory;
        QVERIFY(directory.isValid());
        QFile frame(directory.filePath(QStringLiteral("result.vtu")));
        auto contents = fill_frame();
        contents.replace("-0.01", "1e306");
        QVERIFY(frame.open(QIODevice::WriteOnly));
        QCOMPARE(frame.write(contents), contents.size());
        frame.close();

        const auto utf8 = frame.fileName().toUtf8();
        const std::filesystem::path frame_path(
            std::u8string_view(reinterpret_cast<const char8_t*>(utf8.constData()),
                               static_cast<std::size_t>(utf8.size())));
        try {
            panta::vtk_io::validate_result_surface(frame_path, fixture_source_limit);
            QFAIL("Coordinates overflowing during conversion to millimetres were accepted.");
        } catch (const std::runtime_error& error) {
            QCOMPARE(QString::fromUtf8(error.what()),
                     QStringLiteral("The result frame contains invalid coordinates."));
        }
    }
    void fits_camera_to_aspect_and_margin() {
        vtkNew<vtkActor> actor;
        vtkNew<vtkWebGPURenderer> renderer;
        const auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->vertices = {{{0, 0, 0}}, {{10, 0, 0}}, {{0, 20, 0}}};
        panta::visualization::replace_primitive_geometry(actor, nullptr, mesh, true, {});
        renderer->AddActor(actor);
        for (double aspect : {1.0, 0.25}) {
            panta::visualization::fit_primitive_camera(renderer, actor, aspect, 1.25, true);
            auto* camera = renderer->GetActiveCamera();
            QCOMPARE(camera->GetFocalPoint()[0], 5.0);
            QCOMPARE(camera->GetFocalPoint()[1], 10.0);
            const double expected =
                1.25 * (aspect == 1.0 ? 10.0 : 20.0) / std::tan(0.2617993877991494);
            QVERIFY(std::abs(camera->GetPosition()[2] - expected) < 1e-9);
            QCOMPARE(camera->GetViewAngle(), 30.0);
            QCOMPARE(camera->GetParallelScale(), 1.25 * (aspect == 1.0 ? 10.0 : 20.0));
        }
        auto* camera = renderer->GetActiveCamera();
        camera->SetParallelProjection(true);
        camera->Azimuth(90.0);
        camera->SetWindowCenter(0.4, -0.3);
        panta::visualization::fit_primitive_camera(renderer, actor, 0.25, 1.25, false);
        QCOMPARE(camera->GetWindowCenter()[0], 0.0);
        QCOMPARE(camera->GetWindowCenter()[1], 0.0);
        QVERIFY(std::abs(camera->GetDirectionOfProjection()[0] + 1.0) < 1e-9);
        QVERIFY(std::abs(camera->GetParallelScale() - 12.5) < 1e-9);
        QVERIFY(camera->GetParallelProjection());
        panta::visualization::fit_primitive_camera(renderer, actor, 0.25, 1.25, true);
        QCOMPARE(camera->GetDirectionOfProjection()[2], -1.0);
        QCOMPARE(camera->GetParallelScale(), 25.0);
        QVERIFY(camera->GetParallelProjection());
    }
    void angle_only_preview_smoothing_erases_a_shallow_cad_crease() {
        // 两个独立平面以 atan(0.1) 相交。CAD 拓扑上的锐边可以小于光顺曲面的离散二面角。
        const auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->vertices = {{{0, 0, 0}}, {{1, 0, 0}}, {{0, 1, 0}},
                          {{1, 0, 0}}, {{0, 0, 0}}, {{0, -1, 0.1}}};
        vtkNew<vtkActor> actor;
        vtkNew<vtkWebGPURenderer> renderer;
        panta::visualization::replace_primitive_geometry(actor, nullptr, mesh, false, {});
        renderer->AddActor(actor);
        auto* mapper = vtkPolyDataMapper::SafeDownCast(actor->GetMapper());
        QVERIFY(mapper != nullptr);
        auto* original = mapper->GetInput();
        auto* flat = original->GetPointData()->GetNormals();
        QVERIFY(flat != nullptr);
        QCOMPARE(flat->GetComponent(0, 1), 0.0);
        QVERIFY(flat->GetComponent(4, 1) > 0.09);

        vtkNew<vtkCleanPolyData> shared_points;
        shared_points->SetTolerance(0);
        shared_points->SetInputData(original);
        shared_points->Update();
        shared_points->GetOutput()->GetPointData()->SetNormals(nullptr);
        vtkNew<vtkPolyDataNormals> smooth;
        smooth->SetInputData(shared_points->GetOutput());
        smooth->SetFeatureAngle(15);
        smooth->SplittingOn();
        smooth->Update();
        auto* smoothed = smooth->GetOutput();
        QCOMPARE(smoothed->GetNumberOfPolys(), vtkIdType{2});
        QCOMPARE(smoothed->GetNumberOfPoints(), vtkIdType{4});
        const auto crease_normal = smoothed->GetPointData()->GetNormals()->GetComponent(0, 1);
        QVERIFY(crease_normal > 0.0 && crease_normal < 0.09);
        for (vtkIdType cell = 0; cell < 2; ++cell) {
            vtkIdType count = 0;
            const vtkIdType* vertices = nullptr;
            smoothed->GetPolys()->GetCellAtId(cell, count, vertices);
            QCOMPARE(count, vtkIdType{3});
            for (vtkIdType corner = 0; corner < count; ++corner) {
                std::array<double, 3> position{};
                smoothed->GetPoint(vertices[corner], position.data());
                QCOMPARE(position, mesh->vertices[static_cast<std::size_t>(cell * 3 + corner)]);
            }
        }

        // 给两个已知 CAD 面分别发射射线，比较切换法线后的 VTK 单元顺序及命中点。
        vtkNew<vtkCellPicker> picker;
        for (auto* displayed : {original, smoothed}) {
            mapper->SetInputData(displayed);
            for (vtkIdType face = 0; face < 2; ++face) {
                const double y = face == 0 ? 0.25 : -0.25;
                double start[]{0.25, y, 1.0};
                double end[]{0.25, y, -1.0};
                QVERIFY(picker->Pick3DPoint(start, end, renderer));
                QCOMPARE(picker->GetCellId(), face);
                QVERIFY(std::abs(picker->GetPickPosition()[2] - std::max(0.0, -y * 0.1)) < 1e-9);
            }
        }
    }
    void cad_corner_normals_preserve_creases_and_fallback_per_corner() {
        const auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->vertices = {{{0, 0, 0}}, {{1, 0, 0}}, {{0, 1, 0}},
                          {{1, 0, 0}}, {{0, 0, 0}}, {{0, -1, 0.1}}};
        mesh->corner_normals = {{{0, 1, 0}}, {{0, 1, 0}}, {{0, 1, 0}},
                                {{0, 0, 0}}, {{1, 0, 0}}, {{1, 0, 0}}};

        vtkNew<vtkActor> actor;
        panta::visualization::replace_primitive_geometry(actor, nullptr, mesh, false, {});
        auto* mapper = vtkPolyDataMapper::SafeDownCast(actor->GetMapper());
        QVERIFY(mapper != nullptr);
        auto* poly_data = mapper->GetInput();
        auto* normals = poly_data->GetPointData()->GetNormals();
        QVERIFY(normals != nullptr);
        QCOMPARE(normals->GetNumberOfTuples(), vtkIdType{6});
        for (vtkIdType corner = 0; corner < 3; ++corner) {
            QCOMPARE(normals->GetComponent(corner, 0), 0.0);
            QCOMPARE(normals->GetComponent(corner, 1), 1.0);
            QCOMPARE(normals->GetComponent(corner, 2), 0.0);
        }
        const double fallback_y = 0.1 / std::hypot(0.1, 1.0);
        const double fallback_z = 1.0 / std::hypot(0.1, 1.0);
        QVERIFY(std::abs(normals->GetComponent(3, 1) - fallback_y) < 1e-6);
        QVERIFY(std::abs(normals->GetComponent(3, 2) - fallback_z) < 1e-6);
        QCOMPARE(normals->GetComponent(4, 0), 1.0);
        QCOMPARE(normals->GetComponent(4, 1), 0.0);
        QCOMPARE(normals->GetComponent(5, 0), 1.0);
        QCOMPARE(normals->GetComponent(5, 1), 0.0);

        vtkNew<vtkWebGPURenderer> renderer;
        renderer->AddActor(actor);
        vtkNew<vtkCellPicker> picker;
        double start[]{0.25, 0.25, 1.0};
        double end[]{0.25, 0.25, -1.0};
        QVERIFY(picker->Pick3DPoint(start, end, renderer));
        QCOMPARE(picker->GetCellId(), vtkIdType{0});
        QVERIFY(std::abs(picker->GetPickPosition()[2]) < 1e-9);
    }
};
QTEST_GUILESS_MAIN(PrimitiveSceneTest)
#include "primitive_scene_test.moc"
