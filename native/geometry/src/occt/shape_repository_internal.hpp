/// Native OCCT adapter 之间共享的 shape 访问契约，不进入 installed/public headers。
#pragma once

#include <NCollection_IndexedMap.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <panta/geometry/geometry_import.hpp>

namespace panta::geometry::detail {

using ShapeFaceMap = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

} // namespace panta::geometry::detail
