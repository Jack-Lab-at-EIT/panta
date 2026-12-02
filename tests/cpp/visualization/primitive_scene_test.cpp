// 私有场景构建的 CPU 回归；不创建图形 surface 或提交 GPU 帧。
#include "primitive_scene.hpp"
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
#include <array>
#include <cmath>
#include <cstddef>
#include <memory>
#include <panta/visualization/mesh_source.hpp>
#include <panta/visualization/result_surface.hpp>
#include <vtkAbstractMapper.h>
#include <vtkActor.h>
#include <vtkCamera.h>
#include <vtkDataArray.h>
#include <vtkLookupTable.h>
#include <vtkMapper.h>
#include <vtkNew.h>
#include <vtkPointData.h>
#include <vtkPolyData.h>
#include <vtkPolyDataMapper.h>
#include <vtkProperty.h>
#include <vtkType.h>
#include <vtkWeakPointer.h>
#include <vtkWebGPURenderer.h>

class PrimitiveSceneTest final : public QObject {
    Q_OBJECT
  private slots:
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
    void interpolates_fill_result_fields_across_shared_edges() {
        QTemporaryDir directory;
        QVERIFY(directory.isValid());
        QFile frame(directory.filePath(QStringLiteral("result.vtu")));
        QVERIFY(frame.open(QIODevice::WriteOnly));
        const QByteArray contents =
            R"(<VTKFile type="UnstructuredGrid" version="0.1" byte_order="LittleEndian">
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
        QCOMPARE(frame.write(contents), contents.size());
        frame.close();
        using panta::visualization::FillField;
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
        for (const auto& field : fields) {
            const auto mesh =
                panta::visualization::read_result_surface(frame.fileName(), field.name);
            QCOMPARE(mesh->vertices.size(), std::size_t{18});
            QCOMPARE(mesh->point_scalars.size(), mesh->vertices.size());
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
            QCOMPARE(scalars->GetNumberOfTuples(), vtkIdType{18});
            for (std::size_t index = 0; index < mesh->vertices.size(); ++index) {
                const auto z = mesh->vertices[index][2];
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
            const auto mesh =
                panta::visualization::read_result_surface(frame.fileName(), field.name);
            if (field.name != FillField::Fraction) {
                QCOMPARE(mesh->scalar_range, (std::array{field.lower, field.lower}));
            }
            for (std::size_t face = 0; face < mesh->vertices.size(); face += 3) {
                const bool dry = mesh->vertices[face][2] > 0.0 ||
                                 mesh->vertices[face + 1][2] > 0.0 ||
                                 mesh->vertices[face + 2][2] > 0.0;
                for (std::size_t corner = face; corner < face + 3; ++corner) {
                    if (dry) {
                        QVERIFY(std::isnan(mesh->point_scalars[corner]));
                    } else {
                        QCOMPARE(mesh->point_scalars[corner], field.lower);
                    }
                }
            }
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
};
QTEST_GUILESS_MAIN(PrimitiveSceneTest)
#include "primitive_scene_test.moc"
