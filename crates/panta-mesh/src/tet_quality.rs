//! 常驻四面体的内二面角与半径比，使用正四面体为基准。
use crate::{TetMesh, cross, dot, norm, sub};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityDistribution {
    pub min: f64,
    pub p05: f64,
    pub p50: f64,
    pub p95: f64,
    pub max: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TetQuality {
    pub min_dihedral_degrees: QualityDistribution,
    pub radius_ratio: QualityDistribution,
    /// 与工程 TetMesh 一致，单元 ID 从零开始。
    pub worst_dihedral_element: usize,
    pub worst_radius_ratio_element: usize,
}

/// 计算有效 Mesh IR 的质量分布。分位数取排序后 floor((N - 1) × p) 的值。
/// 数值不可表示或未能取得有效四面体时返回诊断。
pub fn tet_quality(mesh: &TetMesh) -> Result<TetQuality, String> {
    if mesh.tets.is_empty() {
        return Err("mesh has no tetrahedra".to_owned());
    }
    let mut dihedrals = Vec::with_capacity(mesh.tets.len());
    let mut ratios = Vec::with_capacity(mesh.tets.len());
    let mut worst_dihedral_element = 0;
    let mut worst_radius_ratio_element = 0;
    for (index, tet) in mesh.tets.iter().enumerate() {
        let [Some(a), Some(b), Some(c), Some(d)] =
            tet.nodes.map(|node| mesh.nodes.get(node as usize))
        else {
            return Err(format!("tetrahedron {index} references a missing node"));
        };
        let (angle, ratio) = metrics(*a, *b, *c, *d)
            .ok_or_else(|| format!("cannot compute quality for tetrahedron {index}"))?;
        if index == 0 || angle < dihedrals[worst_dihedral_element] {
            worst_dihedral_element = index;
        }
        if index == 0 || ratio > ratios[worst_radius_ratio_element] {
            worst_radius_ratio_element = index;
        }
        dihedrals.push(angle);
        ratios.push(ratio);
    }
    Ok(TetQuality {
        min_dihedral_degrees: distribution(&mut dihedrals),
        radius_ratio: distribution(&mut ratios),
        worst_dihedral_element,
        worst_radius_ratio_element,
    })
}

fn metrics(origin: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Option<(f64, f64)> {
    let edges = [sub(a, origin), sub(b, origin), sub(c, origin)];
    // 先归一尺度，避免计算法向和半径时对毫米量纲重复乘方。
    let length = edges
        .iter()
        .flatten()
        .map(|value| value.abs())
        .fold(0.0, f64::max);
    let [a, b, c] = edges.map(|edge| edge.map(|value| value / length));
    let ab = cross(a, b);
    let bc = cross(b, c);
    let ca = cross(c, a);
    let volume6 = dot(a, bc);
    if !volume6.is_finite() || volume6 <= 0.0 {
        return None;
    }

    let outward = [
        cross(sub(b, a), sub(c, a)),
        bc.map(|v| -v),
        ca.map(|v| -v),
        ab.map(|v| -v),
    ];
    let doubled_areas = outward.map(norm);
    if doubled_areas.contains(&0.0) {
        return None;
    }
    let normals = std::array::from_fn::<_, 4, _>(|face| {
        outward[face].map(|value| value / doubled_areas[face])
    });
    let mut angle = f64::INFINITY;
    for (face, normal) in normals.iter().copied().enumerate() {
        for &other in &normals[face + 1..] {
            let dihedral = norm(cross(normal, other))
                .atan2(-dot(normal, other))
                .to_degrees();
            angle = angle.min(dihedral);
        }
    }
    let center_numerator = std::array::from_fn(|axis| {
        dot(a, a) * bc[axis] + dot(b, b) * ca[axis] + dot(c, c) * ab[axis]
    });
    let circumradius = norm(center_numerator) / (2.0 * volume6);
    let inradius = volume6 / doubled_areas.iter().sum::<f64>();
    let ratio = circumradius / (3.0 * inradius);
    (angle.is_finite() && angle > 0.0 && ratio.is_finite() && ratio > 0.0).then_some((angle, ratio))
}

fn distribution(values: &mut [f64]) -> QualityDistribution {
    let last = values.len() - 1;
    let rank = |p| last / 100 * p + last % 100 * p / 100;
    // 中位秩把另外两个分位数限制在各自的分区。小样本的秩可以重合。
    let median_rank = rank(50);
    let (lower, median, upper) = values.select_nth_unstable_by(median_rank, f64::total_cmp);
    let median = *median;
    let p05 = if rank(5) < median_rank {
        *lower.select_nth_unstable_by(rank(5), f64::total_cmp).1
    } else {
        median
    };
    let p95 = if rank(95) > median_rank {
        *upper
            .select_nth_unstable_by(rank(95) - median_rank - 1, f64::total_cmp)
            .1
    } else {
        median
    };
    QualityDistribution {
        min: lower.iter().copied().fold(median, f64::min),
        p05,
        p50: median,
        p95,
        max: upper.iter().copied().fold(median, f64::max),
    }
}

#[cfg(test)]
mod tests;
