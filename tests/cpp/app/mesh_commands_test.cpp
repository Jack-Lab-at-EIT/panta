/// 以正常 CLI 生成资产，再用独立 VTK XML reader 核对其体单元和边界。
#include <QByteArray>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QProcess>
#include <QProcessEnvironment>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtmetamacros.h>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <array>
#include <cmath>
#include <cstddef>
#include <qtenvironmentvariables.h>
#include <set>
#include <vtkCellData.h>
#include <vtkCellType.h>
#include <vtkDataArray.h>
#include <vtkErrorCode.h>
#include <vtkFieldData.h>
#include <vtkIdList.h>
#include <vtkNew.h>
#include <vtkPoints.h>
#include <vtkTetra.h>
#include <vtkTriangle.h>
#include <vtkType.h>
#include <vtkUnstructuredGrid.h>
#include <vtkXMLUnstructuredGridReader.h>

namespace {

struct Response {
    int exit_code;
    QByteArray output;
    QByteArray errors;
};

Response run(const QStringList& arguments, const QString& directory = {}) {
    QProcess command;
    if (!directory.isEmpty()) {
        command.setWorkingDirectory(directory);
        auto environment = QProcessEnvironment::systemEnvironment();
        for (const auto* variable : {"TMPDIR", "TMP", "TEMP"}) {
            environment.insert(QString::fromLatin1(variable), directory);
        }
        command.setProcessEnvironment(environment);
    }
    command.start(qEnvironmentVariable("PANTA_MESH_TEST_APP"), arguments);
    if (!command.waitForFinished(30'000) || command.exitStatus() != QProcess::NormalExit) {
        return {-1, command.readAllStandardOutput(),
                command.errorString().toUtf8() + command.readAllStandardError()};
    }
    return {command.exitCode(), command.readAllStandardOutput(), command.readAllStandardError()};
}

QByteArray read(const QString& path) {
    QFile file(path);
    return file.open(QFile::ReadOnly) ? file.readAll() : QByteArray{};
}

void check_box_sections(const QTemporaryDir& temporary, const QString& path, vtkIdType tetrahedra,
                        const QString& asset) {
    const auto output = temporary.filePath(QStringLiteral("section.vtu"));
    const auto manifest = read(path);
    const auto command =
        QStringList{QStringLiteral("mesh"), QStringLiteral("section-vtu"), path, asset};
    struct Cut {
        int nx;
        double level;
        double area;
    };
    for (const Cut cut : {Cut{0, 15.0, 200.0}, Cut{1, 20.0, 200.0 * std::sqrt(2.0)}}) {
        const auto section =
            run(command + QStringList{QString::number(cut.nx), QStringLiteral("0"),
                                      QStringLiteral("1"), QStringLiteral("0.5"), output});
        QVERIFY2(section.exit_code == 0, section.errors.constData());
        vtkNew<vtkXMLUnstructuredGridReader> reader;
        reader->SetFileName(QFile::encodeName(output).constData());
        reader->Update();
        QCOMPARE(reader->GetErrorCode(), vtkErrorCode::NoError);
        auto* mesh = reader->GetOutput();
        QVERIFY(mesh->GetNumberOfCells() > 0);
        auto* regions = mesh->GetCellData()->GetArray("region_id");
        auto* sources = mesh->GetCellData()->GetArray("source_tetrahedron_id");
        auto* normal = mesh->GetFieldData()->GetArray("panta_section_normal");
        auto* fraction = mesh->GetFieldData()->GetArray("panta_section_fraction");
        if (regions == nullptr || sources == nullptr || normal == nullptr || fraction == nullptr) {
            QFAIL("Section is missing required VTU arrays");
        }
        QCOMPARE(fraction->GetTuple1(0), 0.5);
        QCOMPARE(normal->GetNumberOfTuples(), 3);
        const double vector_length = std::hypot(static_cast<double>(cut.nx), 1.0);
        QVERIFY(std::abs(normal->GetTuple1(0) - cut.nx / vector_length) < 1e-12);
        QVERIFY(std::abs(normal->GetTuple1(2) - 1.0 / vector_length) < 1e-12);
        for (vtkIdType point = 0; point < mesh->GetNumberOfPoints(); ++point) {
            std::array<double, 3> position{};
            mesh->GetPoint(point, position.data());
            QVERIFY(std::abs(cut.nx * position[0] + position[2] - cut.level) < 1e-8);
        }
        vtkNew<vtkIdList> ids;
        double area = 0.0;
        for (vtkIdType index = 0; index < mesh->GetNumberOfCells(); ++index) {
            QCOMPARE(mesh->GetCellType(index), VTK_TRIANGLE);
            QCOMPARE(regions->GetTuple1(index), 0.0);
            const double source = sources->GetTuple1(index);
            QVERIFY(source >= 0.0 && source < static_cast<double>(tetrahedra));
            mesh->GetCellPoints(index, ids);
            QCOMPARE(ids->GetNumberOfIds(), 3);
            std::array<double, 3> a{};
            std::array<double, 3> b{};
            std::array<double, 3> c{};
            mesh->GetPoint(ids->GetId(0), a.data());
            mesh->GetPoint(ids->GetId(1), b.data());
            mesh->GetPoint(ids->GetId(2), c.data());
            const double normal_x = (b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]);
            const double normal_z = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            QVERIFY(cut.nx * normal_x + normal_z > 0.0);
            area += vtkTriangle::TriangleArea(a.data(), b.data(), c.data());
        }
        QVERIFY(std::abs(area - cut.area) < 1e-6);
    }
    const auto previous_output = read(output);
    QVERIFY(!previous_output.isEmpty());
    const auto invalid =
        run(command + QStringList{QStringLiteral("0"), QStringLiteral("0"), QStringLiteral("0"),
                                  QStringLiteral("0.5"), output});
    QCOMPARE(invalid.exit_code, 2);
    QCOMPARE(read(output), previous_output);
    QCOMPARE(read(path), manifest);
}

} // namespace

class MeshCommandsTest final : public QObject {
    Q_OBJECT
  private slots:
    void vtu_round_trip_data() {
        QTest::addColumn<QString>("fixture");
        QTest::addColumn<QString>("max_size");
        QTest::addColumn<int>("face_count");
        QTest::addColumn<double>("volume");
        QTest::newRow("box") << QStringLiteral("box_mm.step") << QStringLiteral("8") << 6 << 6000.0;
        QTest::newRow("thin-gate")
            << QStringLiteral("thin_gate_mm.step") << QStringLiteral("2") << 11 << 364.0;
    }

    void vtu_round_trip() {
        QFETCH(QString, fixture);
        QFETCH(QString, max_size);
        QFETCH(int, face_count);
        QFETCH(double, volume);
        const QTemporaryDir temporary;
        QVERIFY(temporary.isValid());
        const auto fixtures = qEnvironmentVariable("PANTA_MESH_TEST_FIXTURES");
        const auto path = temporary.filePath(QStringLiteral("Cavity.panta"));
        QVERIFY(QFile::copy(fixtures + QStringLiteral("/mesh_commands_empty.panta"), path));
        const auto original_manifest = read(path);
        QVERIFY(!original_manifest.isEmpty());
        const auto invalid = run({QStringLiteral("mesh"), QStringLiteral("generate"), path,
                                  fixtures + QStringLiteral("/invalid_text.step"), max_size});
        QVERIFY2(invalid.exit_code == 2, invalid.errors.constData());
        QCOMPARE(read(path), original_manifest);

        const auto source = fixtures + QStringLiteral("/") + fixture;
        const auto created =
            run({QStringLiteral("mesh"), QStringLiteral("generate"), path, source, max_size});
        QVERIFY2(created.exit_code == 0, created.errors.constData());
        QVERIFY(created.output.contains("mesh_asset=mesh-step-r1"));
        const auto committed_manifest = read(path);
        QVERIFY(committed_manifest != original_manifest);

        const auto asset_id = QStringLiteral("mesh-step-r1");
        const auto mapping = QJsonDocument::fromJson(committed_manifest)
                                 .object()
                                 .value(QStringLiteral("mesh_assets"))
                                 .toObject()
                                 .value(asset_id)
                                 .toObject()
                                 .value(QStringLiteral("step_generation"))
                                 .toObject()
                                 .value(QStringLiteral("boundary_group_face_ids"))
                                 .toArray();
        QCOMPARE(mapping.size(), face_count);
        const auto listed = run({QStringLiteral("mesh"), QStringLiteral("list"), path});
        QVERIFY2(listed.exit_code == 0, listed.errors.constData());
        const auto sha = QCryptographicHash::hash(read(source), QCryptographicHash::Sha256);
        QVERIFY(listed.output.contains("mesh-step-r1\t1\tsha256:" + sha.toHex()));
        const auto quality =
            run({QStringLiteral("mesh"), QStringLiteral("quality"), path, asset_id});
        QVERIFY2(quality.exit_code == 0, quality.errors.constData());
        QVERIFY(quality.output.contains("min_dihedral_deg min="));
        QVERIFY(quality.output.contains("radius_ratio min="));
        const auto output = temporary.filePath(QStringLiteral("inspection.vtu"));
        const auto exported =
            run({QStringLiteral("mesh"), QStringLiteral("export-vtu"), path, asset_id, output});
        QVERIFY2(exported.exit_code == 0, exported.errors.constData());
        QCOMPARE(read(path), committed_manifest);

        const auto generic = temporary.filePath(QStringLiteral("mesh.vtu"));
        const QStringList command{QStringLiteral("export"), QStringLiteral("mesh"), path, asset_id,
                                  generic};
        const auto first = run(command);
        QVERIFY2(first.exit_code == 0, first.errors.constData());
        QCOMPARE(read(generic), read(output));
        QCOMPARE(run(command).exit_code, 2);
        QCOMPARE(run(command + QStringList{QStringLiteral("--overwrite")}).exit_code, 0);
        QCOMPARE(read(generic), read(output));
        QCOMPARE(read(path), committed_manifest);

        vtkNew<vtkXMLUnstructuredGridReader> reader;
        reader->SetFileName(QFile::encodeName(output).constData());
        reader->Update();
        QCOMPARE(reader->GetErrorCode(), vtkErrorCode::NoError);
        auto* mesh = reader->GetOutput();
        QVERIFY(mesh->GetPoints() != nullptr);
        QCOMPARE(mesh->GetPoints()->GetDataType(), VTK_DOUBLE);
        auto* cell_data = mesh->GetCellData();
        auto* regions = cell_data->GetArray("region_id");
        auto* groups = cell_data->GetArray("boundary_group_id");
        auto* faces = cell_data->GetArray("source_face_id");
        auto* digest = mesh->GetFieldData()->GetArray("panta_source_sha256");
        auto* length_unit = mesh->GetFieldData()->GetArray("panta_mm_per_unit");
        auto* revision = mesh->GetFieldData()->GetArray("panta_mesh_revision");
        QVERIFY(regions != nullptr && groups != nullptr && faces != nullptr);
        QVERIFY(digest != nullptr && length_unit != nullptr && revision != nullptr);
        QCOMPARE(digest->GetNumberOfTuples(), 32);
        for (vtkIdType index = 0; index < digest->GetNumberOfTuples(); ++index) {
            QCOMPARE(digest->GetTuple1(index), static_cast<unsigned char>(sha.at(index)));
        }
        QCOMPARE(length_unit->GetTuple1(0), 1.0);
        QCOMPARE(revision->GetTuple1(0), 1.0);
        vtkNew<vtkIdList> ids;
        std::set<double> face_ids;
        std::set<double> inlet_groups;
        std::array<vtkIdType, 6> box_face_triangle_counts{};
        vtkIdType tetrahedra = 0;
        double actual_volume = 0.0;
        double inlet_area = 0.0;
        for (vtkIdType index = 0; index < mesh->GetNumberOfCells(); ++index) {
            mesh->GetCellPoints(index, ids);
            std::array<double, 3> a{};
            std::array<double, 3> b{};
            std::array<double, 3> c{};
            QVERIFY(ids->GetNumberOfIds() >= 3);
            mesh->GetPoint(ids->GetId(0), a.data());
            mesh->GetPoint(ids->GetId(1), b.data());
            mesh->GetPoint(ids->GetId(2), c.data());
            if (mesh->GetCellType(index) == VTK_TETRA) {
                QCOMPARE(ids->GetNumberOfIds(), 4);
                QCOMPARE(regions->GetTuple1(index), 0.0);
                QCOMPARE(groups->GetTuple1(index), -1.0);
                QCOMPARE(faces->GetTuple1(index), -1.0);
                std::array<double, 3> d{};
                mesh->GetPoint(ids->GetId(3), d.data());
                const auto cell_volume =
                    vtkTetra::ComputeVolume(a.data(), b.data(), c.data(), d.data());
                QVERIFY(cell_volume > 0.0);
                actual_volume += cell_volume;
                ++tetrahedra;
                continue;
            }
            QCOMPARE(mesh->GetCellType(index), VTK_TRIANGLE);
            QCOMPARE(ids->GetNumberOfIds(), 3);
            QCOMPARE(regions->GetTuple1(index), -1.0);
            const auto group = groups->GetTuple1(index);
            QVERIFY(group >= 0.0 && group < static_cast<double>(mapping.size()) &&
                    group == std::trunc(group));
            QCOMPARE(faces->GetTuple1(index), mapping.at(static_cast<int>(group)).toInt(-1));
            face_ids.insert(faces->GetTuple1(index));
            if (fixture == QStringLiteral("box_mm.step")) {
                // 夹具 README 记录了 STEP 源面的物理平面；按面 ID 独立核对其边界坐标。
                static constexpr std::array<int, 6> axes{0, 0, 1, 1, 2, 2};
                static constexpr std::array<double, 6> positions{0., 10., 0., 20., 0., 30.};
                const auto face_id = static_cast<std::size_t>(faces->GetTuple1(index));
                QVERIFY(face_id < axes.size());
                ++box_face_triangle_counts[face_id];
                for (const auto* point : {a.data(), b.data(), c.data()}) {
                    QVERIFY2(
                        std::abs(point[axes[face_id]] - positions[face_id]) < 1e-6,
                        qPrintable(QStringLiteral("source face %1 is not on its expected box plane")
                                       .arg(face_id)));
                }
            }
            if (std::abs(a[2] - 2.5) < 1e-8 && std::abs(b[2] - 2.5) < 1e-8 &&
                std::abs(c[2] - 2.5) < 1e-8) {
                inlet_groups.insert(groups->GetTuple1(index));
                inlet_area += vtkTriangle::TriangleArea(a.data(), b.data(), c.data());
            }
        }
        QCOMPARE(face_ids.size(), static_cast<std::size_t>(face_count));
        QVERIFY(std::abs(actual_volume - volume) < 1e-6);
        auto quality_report = quality.output;
        quality_report.replace("\r\n", "\n");
        QVERIFY(quality_report.contains("tetrahedra=" + QByteArray::number(tetrahedra) + '\n'));
        if (face_count == 11) {
            QCOMPARE(inlet_groups.size(), 1U);
            QVERIFY(std::abs(inlet_area - 4.0) < 1e-6);
        }
        if (fixture == QStringLiteral("box_mm.step")) {
            for (const auto triangle_count : box_face_triangle_counts) {
                QVERIFY(triangle_count > 0);
            }
            check_box_sections(temporary, path, tetrahedra, asset_id);
        }
    }
};

QTEST_GUILESS_MAIN(MeshCommandsTest)
#include "mesh_commands_test.moc"
