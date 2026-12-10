// 通过同一次 STEP 转换的实体映射，将图层成员解析为显示形状的面。
#include "occt_import.hpp"
#include "shape_repository_internal.hpp"
#include <STEPControl_Reader.hxx>
#include <Standard_Handle.hxx>
#include <StepData_StepModel.hxx>
#include <StepRepr_RepresentationItem.hxx>
#include <StepVisual_PresentationLayerAssignment.hxx>
#include <StepVisual_PresentationRepresentation.hxx>
#include <StepVisual_StyledItem.hxx>
#include <StepVisual_StyledItemTarget.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_TShape.hxx>
#include <TransferBRep.hxx>
#include <XSControl_TransferReader.hxx>
#include <XSControl_WorkSession.hxx>
#include <algorithm>
#include <cstddef>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

namespace panta::geometry::detail {
namespace {

using StepLayer = occ::handle<StepVisual_PresentationLayerAssignment>;
using FaceInstances = std::unordered_multimap<const TopoDS_TShape*, int>;

void collect_member_faces(const occ::handle<Standard_Transient>& item,
                          const occ::handle<Transfer_TransientProcess>& process,
                          ShapeFaceMap& output) {
    auto target = item;
    if (const auto style = occ::down_cast<StepVisual_StyledItem>(item); !style.IsNull())
        target = style->ItemAP242().Value();
    if (target.IsNull())
        return;
    const auto member = TransferBRep::ShapeResult(process, target);
    if (!member.IsNull())
        TopExp::MapShapes(member, TopAbs_FACE, output);
}

ShapeFaceMap assigned_faces(const StepLayer& layer,
                            const occ::handle<Transfer_TransientProcess>& process,
                            const ShapeFaceMap& faces, const FaceInstances& instances) {
    ShapeFaceMap members;
    for (int index = 1; index <= layer->NbAssignedItems(); ++index) {
        const auto item = layer->AssignedItemsValue(index);
        ShapeFaceMap member_faces;
        const auto representation = item.PresentationRepresentation();
        if (representation.IsNull()) {
            collect_member_faces(item.Value(), process, member_faces);
        } else if (!representation->Items().IsNull()) {
            for (int subitem = 1; subitem <= representation->NbItems(); ++subitem)
                collect_member_faces(representation->ItemsValue(subitem), process, member_faces);
        }
        for (const auto& face : member_faces) {
            if (face.Location().IsIdentity()) {
                // STEP 层可引用装配定义，此时成员随该定义的各个实例显示。
                const auto [first, last] = instances.equal_range(face.TShape().get());
                for (auto instance = first; instance != last; ++instance)
                    members.Add(faces(instance->second));
            } else if (faces.Contains(face)) {
                members.Add(face);
            }
        }
    }
    return members;
}

std::vector<DecodedLayer> source_layers(const STEPControl_Reader& reader,
                                        const TopoDS_Shape& shape) {
    const auto model = reader.StepModel();
    std::vector<StepLayer> assignments;
    for (int index = 1; index <= model->NbEntities(); ++index) {
        const auto layer =
            occ::down_cast<StepVisual_PresentationLayerAssignment>(model->Value(index));
        if (!layer.IsNull() && !layer->AssignedItems().IsNull())
            assignments.push_back(layer);
    }
    if (assignments.empty())
        return {};

    ShapeFaceMap faces;
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    FaceInstances instances;
    for (int index = 1; index <= faces.Extent(); ++index)
        instances.emplace(faces(index).TShape().get(), index);

    const auto& process = reader.WS()->TransferReader()->TransientProcess();
    std::vector<DecodedLayer> layers;
    std::vector<DecodedLayer> unnamed_layers;
    for (const auto& layer : assignments) {
        auto members = assigned_faces(layer, process, faces, instances);
        if (members.IsEmpty())
            continue;
        const auto step_name = layer->Name();
        std::string name = step_name.IsNull() ? "" : step_name->ToCString();
        if (name.empty()) {
            unnamed_layers.push_back({{}, std::move(members)});
            continue;
        }
        auto existing = std::ranges::find(layers, name, &DecodedLayer::name);
        if (existing == layers.end()) {
            layers.push_back({std::move(name), std::move(members)});
        } else {
            for (const auto& face : members)
                existing->faces.Add(face);
        }
    }

    std::unordered_set<std::string> used_names;
    for (const auto& layer : layers)
        used_names.insert(layer.name);
    std::size_t generated_index = 1;
    for (auto& layer : unnamed_layers) {
        std::string name;
        do {
            name = "Layer " + std::to_string(generated_index++);
        } while (used_names.contains(name));
        used_names.insert(name);
        layer.name = std::move(name);
        layers.push_back(std::move(layer));
    }
    return layers;
}

std::vector<DecodedLayer> solid_layers(const TopoDS_Shape& shape) {
    ShapeFaceMap solids;
    TopExp::MapShapes(shape, TopAbs_SOLID, solids);
    if (solids.Extent() <= 1)
        return {};
    std::vector<DecodedLayer> layers;
    for (const auto& solid : solids) {
        DecodedLayer body;
        TopExp::MapShapes(solid, TopAbs_FACE, body.faces);
        layers.push_back(std::move(body));
    }
    return layers;
}

} // namespace

std::vector<DecodedLayer> step_layers(const STEPControl_Reader& reader, const TopoDS_Shape& shape) {
    auto layers = source_layers(reader, shape);
    if (layers.empty())
        layers = solid_layers(shape);
    if (layers.empty())
        return layers;

    ShapeFaceMap assigned;
    for (const auto& layer : layers) {
        for (const auto& face : layer.faces)
            assigned.Add(face);
    }
    ShapeFaceMap faces;
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    DecodedLayer unassigned;
    for (const auto& face : faces) {
        if (!assigned.Contains(face))
            unassigned.faces.Add(face);
    }
    if (!unassigned.faces.IsEmpty())
        layers.push_back(std::move(unassigned));
    return layers;
}

} // namespace panta::geometry::detail
