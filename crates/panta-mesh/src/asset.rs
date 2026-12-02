//! 面向工程旁置文件的版本化 Mesh 编解码；不依赖 VTK / Netgen 内存布局。

use crate::{SurfaceMesh, TetMesh, validate_tet_mesh};
use sha2::{Digest, Sha256};
use std::fmt::{Display, Formatter};
use std::io::{self, BufReader, Read, Write};
use zstd::stream::{Decoder, Encoder};

const MAGIC: &[u8; 8] = b"PNTMESH\0";
pub const MESH_ASSET_FORMAT_VERSION: u32 = 2;
const HEADER_SIZE: usize = 56;
const SURFACE_COUNT_BYTES: usize = size_of::<u64>();
const SURFACE_TRIANGLE_BYTES: usize = 3 * 3 * size_of::<f64>();
const SURFACE_KIND: u8 = 1;
const TET_KIND: u8 = 2;
const ZSTD_CODEC: u8 = 1;

/// 未压缩表面 Mesh 资产的布局字节数，包含文件头与面数，不估算进程总内存。
/// 超出 `u64` 时饱和，供资源提醒使用；不据此分配或限制网格规模。
pub fn surface_mesh_expanded_bytes(triangle_count: u64) -> u64 {
    triangle_count
        .saturating_mul(SURFACE_TRIANGLE_BYTES as u64)
        .saturating_add((HEADER_SIZE + SURFACE_COUNT_BYTES) as u64)
}

#[derive(Debug, Clone, PartialEq)]
pub enum MeshAsset {
    Surface(SurfaceMesh),
    Volume(TetMesh),
}

pub enum MeshAssetRef<'a> {
    Surface(&'a SurfaceMesh),
    Volume(&'a TetMesh),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeAssetMetadata {
    pub tet_count: u64,
    pub region_count: u32,
    pub boundary_group_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshAssetError {
    InvalidHeader,
    UnsupportedVersion(u32),
    UnsupportedKind(u8),
    UnsupportedUnits(u8),
    InvalidLength,
    ChecksumMismatch,
    UnsupportedCodec(u8),
    CodecFailed,
    InvalidMesh,
    SizeOverflow,
    AllocationFailed,
}

impl Display for MeshAssetError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for MeshAssetError {}

/// 编码固定小端 IEEE-754 / u32 字段，并以 Zstandard 压缩 payload。
pub fn encode_mesh_asset(mesh: &MeshAsset) -> Result<(Vec<u8>, String), MeshAssetError> {
    match mesh {
        MeshAsset::Surface(mesh) => encode_surface_asset(mesh),
        MeshAsset::Volume(mesh) => encode_volume_asset(mesh),
    }
}

pub fn encode_mesh_asset_ref(mesh: MeshAssetRef<'_>) -> Result<(Vec<u8>, String), MeshAssetError> {
    match mesh {
        MeshAssetRef::Surface(mesh) => encode_surface_asset(mesh),
        MeshAssetRef::Volume(mesh) => encode_volume_asset(mesh),
    }
}

fn encode_payload(
    kind: u8,
    write_payload: impl FnOnce(&mut Encoder<'static, FallibleVecWriter>) -> Result<(), MeshAssetError>,
) -> Result<(Vec<u8>, String), MeshAssetError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(HEADER_SIZE)
        .map_err(|_| MeshAssetError::AllocationFailed)?;
    output.resize(HEADER_SIZE, 0);
    let mut encoder = Encoder::new(FallibleVecWriter(output), 3).map_err(map_codec_error)?;
    write_payload(&mut encoder)?;
    let mut bytes = encoder.finish().map_err(map_codec_error)?.into_inner();
    let payload_len =
        u64::try_from(bytes.len() - HEADER_SIZE).map_err(|_| MeshAssetError::SizeOverflow)?;
    let digest = Sha256::digest(&bytes[HEADER_SIZE..]);
    let digest_text = format!("sha256:{digest:x}");
    bytes[..8].copy_from_slice(MAGIC);
    bytes[8..12].copy_from_slice(&MESH_ASSET_FORMAT_VERSION.to_le_bytes());
    bytes[12] = kind;
    bytes[13] = 1; // Coordinates are stored in millimeters.
    bytes[14] = ZSTD_CODEC;
    bytes[16..24].copy_from_slice(&payload_len.to_le_bytes());
    bytes[24..56].copy_from_slice(&digest);
    Ok((bytes, digest_text))
}

struct FallibleVecWriter(Vec<u8>);

impl FallibleVecWriter {
    fn into_inner(self) -> Vec<u8> {
        self.0
    }
}

impl Write for FallibleVecWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0
            .try_reserve(buffer.len())
            .map_err(|error| io::Error::new(io::ErrorKind::OutOfMemory, error))?;
        self.0.extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn map_codec_error(error: io::Error) -> MeshAssetError {
    if error.kind() == io::ErrorKind::OutOfMemory {
        MeshAssetError::AllocationFailed
    } else {
        MeshAssetError::CodecFailed
    }
}

/// 验证格式、长度与内容摘要后解码，并对所有浮点坐标和体网格连接关系校验。
pub fn decode_mesh_asset(bytes: &[u8]) -> Result<MeshAsset, MeshAssetError> {
    decode_mesh_asset_with_digest(bytes).map(|(mesh, _)| mesh)
}

pub fn decode_mesh_asset_with_digest(bytes: &[u8]) -> Result<(MeshAsset, String), MeshAssetError> {
    if bytes.len() < HEADER_SIZE || &bytes[..8] != MAGIC {
        return Err(MeshAssetError::InvalidHeader);
    }
    let declared_len = mesh_asset_encoded_len(&bytes[..HEADER_SIZE])?;
    if declared_len != bytes.len() {
        return Err(MeshAssetError::InvalidLength);
    }
    let payload = &bytes[HEADER_SIZE..];
    let digest = Sha256::digest(payload);
    if digest[..] != bytes[24..56] {
        return Err(MeshAssetError::ChecksumMismatch);
    }
    let mesh = match bytes[12] {
        SURFACE_KIND => decode_payload(payload, decode_surface).map(MeshAsset::Surface),
        TET_KIND => decode_payload(payload, decode_volume).map(MeshAsset::Volume),
        other => Err(MeshAssetError::UnsupportedKind(other)),
    }?;
    Ok((mesh, format!("sha256:{digest:x}")))
}

/// 从完整固定长度头部验证格式并返回总字节长度，以便流式读取端先拒绝异常文件。
pub fn mesh_asset_encoded_len(header: &[u8]) -> Result<usize, MeshAssetError> {
    if header.len() != HEADER_SIZE || &header[..8] != MAGIC {
        return Err(MeshAssetError::InvalidHeader);
    }
    let version = u32::from_le_bytes(
        header[8..12]
            .try_into()
            .map_err(|_| MeshAssetError::InvalidHeader)?,
    );
    if version != MESH_ASSET_FORMAT_VERSION {
        return Err(MeshAssetError::UnsupportedVersion(version));
    }
    if !matches!(header[12], SURFACE_KIND | TET_KIND) {
        return Err(MeshAssetError::UnsupportedKind(header[12]));
    }
    if header[13] != 1 {
        return Err(MeshAssetError::UnsupportedUnits(header[13]));
    }
    if header[14] != ZSTD_CODEC {
        return Err(MeshAssetError::UnsupportedCodec(header[14]));
    }
    if header[15] != 0 {
        return Err(MeshAssetError::InvalidHeader);
    }
    let payload_len = u64::from_le_bytes(
        header[16..24]
            .try_into()
            .map_err(|_| MeshAssetError::InvalidHeader)?,
    );
    let payload_len = usize::try_from(payload_len).map_err(|_| MeshAssetError::InvalidLength)?;
    let total_len = HEADER_SIZE
        .checked_add(payload_len)
        .ok_or(MeshAssetError::InvalidLength)?;
    Ok(total_len)
}

/// 核对已提交资产的固定头，只读取体网格计数所需的压缩前缀。
/// 头内摘要与清单对照，连接关系及完整载荷摘要留给正式的资产读取。
pub fn read_volume_asset_metadata(
    mut reader: impl Read,
    file_length: u64,
    expected_digest: &str,
) -> Result<VolumeAssetMetadata, MeshAssetError> {
    let mut header = [0; HEADER_SIZE];
    read_exact(&mut reader, &mut header)?;
    if mesh_asset_encoded_len(&header)? as u64 != file_length {
        return Err(MeshAssetError::InvalidLength);
    }
    if header[12] != TET_KIND {
        return Err(MeshAssetError::UnsupportedKind(header[12]));
    }
    if !header_digest_matches(&header[24..], expected_digest) {
        return Err(MeshAssetError::ChecksumMismatch);
    }

    let block_size = u64::from(zstd::zstd_safe::BLOCKSIZE_MAX);
    let payload_length = file_length - HEADER_SIZE as u64;
    // v2 编码的首个 Zstd 块含计数前缀。两块长度留出帧头和块头空间，且可
    // 限制畸形载荷对元数据读取所需的 I/O；没有足够前缀时不返回估计值。
    let prefix = reader.take(payload_length.min(block_size * 2));
    let mut decoder = Decoder::new(prefix)
        .map_err(map_codec_error)?
        .single_frame();
    let counts = VolumePayloadCounts::read(&mut decoder)?;
    let tet_count = counts.tet_count as u64;
    // 每个有效 Zstd 块至少占用一个载荷字节，展开最多一个块长度。
    let expansion_limit = payload_length.saturating_mul(block_size);
    if counts.decoded_size()? as u64 > expansion_limit
        || !(4..=u64::from(u32::MAX) + 1).contains(&(counts.node_count as u64))
        || tet_count == 0
        || counts.boundary_count > counts.tet_count.saturating_mul(4)
        || counts.region_count == 0
        || u64::from(counts.region_count) > tet_count
        || counts.boundary_group_count as usize > counts.boundary_count
    {
        return Err(MeshAssetError::InvalidLength);
    }
    Ok(VolumeAssetMetadata {
        tet_count,
        region_count: counts.region_count,
        boundary_group_count: counts.boundary_group_count,
    })
}

fn header_digest_matches(header_digest: &[u8], expected: &str) -> bool {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let Some(text) = expected.strip_prefix("sha256:") else {
        return false;
    };
    let (digits, tail) = text.as_bytes().as_chunks::<2>();
    tail.is_empty()
        && digits.len() == header_digest.len()
        && header_digest.iter().zip(digits).all(|(&byte, &pair)| {
            pair == [HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 0x0f)]]
        })
}

fn encode_surface_asset(mesh: &SurfaceMesh) -> Result<(Vec<u8>, String), MeshAssetError> {
    if mesh.triangles.is_empty()
        || mesh
            .triangles
            .iter()
            .flatten()
            .flatten()
            .any(|coordinate| !coordinate.is_finite())
    {
        return Err(MeshAssetError::InvalidMesh);
    }
    let count = u64::try_from(mesh.triangles.len()).map_err(|_| MeshAssetError::SizeOverflow)?;
    encode_payload(SURFACE_KIND, |encoder| {
        encoder
            .write_all(&count.to_le_bytes())
            .map_err(map_codec_error)?;
        for triangle in &mesh.triangles {
            let mut encoded_triangle = [0; SURFACE_TRIANGLE_BYTES];
            for (index, coordinate) in triangle.iter().flatten().enumerate() {
                let offset = index * 8;
                encoded_triangle[offset..offset + 8].copy_from_slice(&coordinate.to_le_bytes());
            }
            encoder
                .write_all(&encoded_triangle)
                .map_err(map_codec_error)?;
        }
        Ok(())
    })
}

struct DecodeStream<R> {
    reader: R,
    failed: bool,
}

impl<R: Read> Read for DecodeStream<R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let result = self.reader.read(output);
        self.failed |= result.is_err();
        result
    }
}

fn decode_payload<T>(
    payload: &[u8],
    decode: impl Fn(&mut dyn Read) -> Result<T, MeshAssetError>,
) -> Result<T, MeshAssetError> {
    // 压缩输入已在内存中，缓冲解压输出以合并逐记录的 Zstd 调用。
    let (result, stream_failed) = {
        let reader = Decoder::with_buffer(payload).map_err(|_| MeshAssetError::CodecFailed)?;
        let mut stream = BufReader::new(DecodeStream {
            reader,
            failed: false,
        });
        let result = decode(&mut stream);
        (result, stream.get_ref().failed)
    };
    if stream_failed {
        // 预读可能先碰到坏尾帧，按记录重新定位首个错误（任务 157）。
        let mut stream = Decoder::new(payload).map_err(|_| MeshAssetError::CodecFailed)?;
        decode(&mut stream)
    } else {
        result
    }
}

fn decode_surface(reader: &mut dyn Read) -> Result<SurfaceMesh, MeshAssetError> {
    let count = usize::try_from(read_u64(reader)?).map_err(|_| MeshAssetError::InvalidLength)?;
    if count == 0
        || count
            .checked_mul(SURFACE_TRIANGLE_BYTES)
            .and_then(|size| size.checked_add(SURFACE_COUNT_BYTES))
            .is_none()
    {
        return Err(MeshAssetError::InvalidLength);
    }
    let mut triangles = Vec::new();
    triangles
        .try_reserve_exact(count)
        .map_err(|_| MeshAssetError::AllocationFailed)?;
    for _ in 0..count {
        let mut encoded_triangle = [0; SURFACE_TRIANGLE_BYTES];
        read_exact(reader, &mut encoded_triangle)?;
        let mut triangle = [[0.0; 3]; 3];
        for (index, coordinate) in triangle.iter_mut().flatten().enumerate() {
            let offset = index * 8;
            *coordinate = f64::from_le_bytes(
                encoded_triangle[offset..offset + 8]
                    .try_into()
                    .map_err(|_| MeshAssetError::InvalidLength)?,
            );
            if !coordinate.is_finite() {
                return Err(MeshAssetError::InvalidMesh);
            }
        }
        triangles.push(triangle);
    }
    ensure_decompressed_eof(reader)?;
    Ok(SurfaceMesh { triangles })
}

fn encode_volume_asset(mesh: &TetMesh) -> Result<(Vec<u8>, String), MeshAssetError> {
    if !validate_tet_mesh(mesh).is_ok() {
        return Err(MeshAssetError::InvalidMesh);
    }
    let node_count = u64::try_from(mesh.nodes.len()).map_err(|_| MeshAssetError::SizeOverflow)?;
    let tet_count = u64::try_from(mesh.tets.len()).map_err(|_| MeshAssetError::SizeOverflow)?;
    let boundary_count =
        u64::try_from(mesh.boundary.len()).map_err(|_| MeshAssetError::SizeOverflow)?;
    encode_payload(TET_KIND, |encoder| {
        encoder
            .write_all(&node_count.to_le_bytes())
            .map_err(map_codec_error)?;
        encoder
            .write_all(&tet_count.to_le_bytes())
            .map_err(map_codec_error)?;
        encoder
            .write_all(&boundary_count.to_le_bytes())
            .map_err(map_codec_error)?;
        encoder
            .write_all(&mesh.region_count.to_le_bytes())
            .map_err(map_codec_error)?;
        encoder
            .write_all(&mesh.boundary_group_count.to_le_bytes())
            .map_err(map_codec_error)?;
        for node in &mesh.nodes {
            let mut encoded_node = [0; 24];
            for (index, coordinate) in node.iter().enumerate() {
                let offset = index * 8;
                encoded_node[offset..offset + 8].copy_from_slice(&coordinate.to_le_bytes());
            }
            encoder.write_all(&encoded_node).map_err(map_codec_error)?;
        }
        for tet in &mesh.tets {
            let mut encoded_tet = [0; 20];
            for (index, node) in tet.nodes.into_iter().enumerate() {
                let offset = index * 4;
                encoded_tet[offset..offset + 4].copy_from_slice(&node.to_le_bytes());
            }
            encoded_tet[16..20].copy_from_slice(&tet.region.to_le_bytes());
            encoder.write_all(&encoded_tet).map_err(map_codec_error)?;
        }
        for triangle in &mesh.boundary {
            let mut encoded_triangle = [0; 16];
            for (index, node) in triangle.nodes.into_iter().enumerate() {
                let offset = index * 4;
                encoded_triangle[offset..offset + 4].copy_from_slice(&node.to_le_bytes());
            }
            encoded_triangle[12..16].copy_from_slice(&triangle.group.to_le_bytes());
            encoder
                .write_all(&encoded_triangle)
                .map_err(map_codec_error)?;
        }
        Ok(())
    })
}

struct VolumePayloadCounts {
    node_count: usize,
    tet_count: usize,
    boundary_count: usize,
    region_count: u32,
    boundary_group_count: u32,
}

impl VolumePayloadCounts {
    fn read(reader: &mut (impl Read + ?Sized)) -> Result<Self, MeshAssetError> {
        let count = |value| usize::try_from(value).map_err(|_| MeshAssetError::InvalidLength);
        Ok(Self {
            node_count: count(read_u64(reader)?)?,
            tet_count: count(read_u64(reader)?)?,
            boundary_count: count(read_u64(reader)?)?,
            region_count: read_u32(reader)?,
            boundary_group_count: read_u32(reader)?,
        })
    }

    fn decoded_size(&self) -> Result<usize, MeshAssetError> {
        let size_overflow = MeshAssetError::SizeOverflow;
        let nodes = self.node_count.checked_mul(24).ok_or(size_overflow)?;
        let tets = self.tet_count.checked_mul(20).ok_or(size_overflow)?;
        let boundary = self.boundary_count.checked_mul(16).ok_or(size_overflow)?;
        nodes
            .checked_add(tets)
            .and_then(|size| size.checked_add(boundary))
            .and_then(|size| size.checked_add(32))
            .ok_or(size_overflow)
    }
}

fn decode_volume(reader: &mut dyn Read) -> Result<TetMesh, MeshAssetError> {
    let counts = VolumePayloadCounts::read(reader)?;
    counts.decoded_size()?;
    let VolumePayloadCounts {
        node_count,
        tet_count,
        boundary_count,
        region_count,
        boundary_group_count,
    } = counts;
    let mut nodes = Vec::new();
    nodes
        .try_reserve_exact(node_count)
        .map_err(|_| MeshAssetError::AllocationFailed)?;
    for _ in 0..node_count {
        let mut encoded_node = [0; 24];
        read_exact(reader, &mut encoded_node)?;
        let mut node = [0.0; 3];
        for (index, coordinate) in node.iter_mut().enumerate() {
            let offset = index * 8;
            *coordinate = f64::from_le_bytes(
                encoded_node[offset..offset + 8]
                    .try_into()
                    .map_err(|_| MeshAssetError::InvalidLength)?,
            );
            if !coordinate.is_finite() {
                return Err(MeshAssetError::InvalidMesh);
            }
        }
        nodes.push(node);
    }
    let mut tets = Vec::new();
    tets.try_reserve_exact(tet_count)
        .map_err(|_| MeshAssetError::AllocationFailed)?;
    for _ in 0..tet_count {
        let mut encoded_tet = [0; 20];
        read_exact(reader, &mut encoded_tet)?;
        tets.push(crate::Tetrahedron {
            nodes: [
                u32::from_le_bytes(
                    encoded_tet[0..4]
                        .try_into()
                        .map_err(|_| MeshAssetError::InvalidLength)?,
                ),
                u32::from_le_bytes(
                    encoded_tet[4..8]
                        .try_into()
                        .map_err(|_| MeshAssetError::InvalidLength)?,
                ),
                u32::from_le_bytes(
                    encoded_tet[8..12]
                        .try_into()
                        .map_err(|_| MeshAssetError::InvalidLength)?,
                ),
                u32::from_le_bytes(
                    encoded_tet[12..16]
                        .try_into()
                        .map_err(|_| MeshAssetError::InvalidLength)?,
                ),
            ],
            region: u32::from_le_bytes(
                encoded_tet[16..20]
                    .try_into()
                    .map_err(|_| MeshAssetError::InvalidLength)?,
            ),
        });
    }
    let mut boundary = Vec::new();
    boundary
        .try_reserve_exact(boundary_count)
        .map_err(|_| MeshAssetError::AllocationFailed)?;
    for _ in 0..boundary_count {
        let mut encoded_triangle = [0; 16];
        read_exact(reader, &mut encoded_triangle)?;
        boundary.push(crate::SurfaceTriangle {
            nodes: [
                u32::from_le_bytes(
                    encoded_triangle[0..4]
                        .try_into()
                        .map_err(|_| MeshAssetError::InvalidLength)?,
                ),
                u32::from_le_bytes(
                    encoded_triangle[4..8]
                        .try_into()
                        .map_err(|_| MeshAssetError::InvalidLength)?,
                ),
                u32::from_le_bytes(
                    encoded_triangle[8..12]
                        .try_into()
                        .map_err(|_| MeshAssetError::InvalidLength)?,
                ),
            ],
            group: u32::from_le_bytes(
                encoded_triangle[12..16]
                    .try_into()
                    .map_err(|_| MeshAssetError::InvalidLength)?,
            ),
        });
    }
    ensure_decompressed_eof(reader)?;
    let mesh = TetMesh {
        nodes,
        tets,
        boundary,
        region_count,
        boundary_group_count,
    };
    if !validate_tet_mesh(&mesh).is_ok() {
        return Err(MeshAssetError::InvalidMesh);
    }
    Ok(mesh)
}

fn read_exact(reader: &mut (impl Read + ?Sized), bytes: &mut [u8]) -> Result<(), MeshAssetError> {
    reader
        .read_exact(bytes)
        .map_err(|_| MeshAssetError::InvalidLength)
}

fn read_u64(reader: &mut (impl Read + ?Sized)) -> Result<u64, MeshAssetError> {
    let mut bytes = [0; 8];
    read_exact(reader, &mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn read_u32(reader: &mut (impl Read + ?Sized)) -> Result<u32, MeshAssetError> {
    let mut bytes = [0; 4];
    read_exact(reader, &mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn ensure_decompressed_eof(reader: &mut (impl Read + ?Sized)) -> Result<(), MeshAssetError> {
    let mut extra = [0; 1];
    if reader
        .read(&mut extra)
        .map_err(|_| MeshAssetError::CodecFailed)?
        == 0
    {
        Ok(())
    } else {
        Err(MeshAssetError::InvalidLength)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        HEADER_SIZE, MeshAsset, MeshAssetError, VolumeAssetMetadata, decode_mesh_asset,
        encode_mesh_asset, mesh_asset_encoded_len, read_volume_asset_metadata,
        surface_mesh_expanded_bytes,
    };
    use crate::{SurfaceMesh, SurfaceTriangle, TetMesh, Tetrahedron};
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};

    #[test]
    fn expanded_surface_size_matches_the_encoded_layout() -> Result<(), Box<dyn std::error::Error>>
    {
        let mesh = MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[1.0, 2.0, 3.0]; 3]; 2],
        });
        let (bytes, _) = encode_mesh_asset(&mesh)?;
        let raw_payload = zstd::stream::decode_all(&bytes[HEADER_SIZE..])?;
        assert_eq!(
            surface_mesh_expanded_bytes(2),
            (HEADER_SIZE + raw_payload.len()) as u64
        );
        assert_eq!(surface_mesh_expanded_bytes(0), 64);
        assert_eq!(surface_mesh_expanded_bytes(u64::MAX), u64::MAX);
        Ok(())
    }

    fn sidecar_with_repacked_payload(
        original: &[u8],
        raw_payload: &[u8],
    ) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let payload = zstd::stream::encode_all(raw_payload, 3)?;
        sidecar_with_compressed_payload(original, &payload)
    }

    fn sidecar_with_compressed_payload(
        original: &[u8],
        payload: &[u8],
    ) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut bytes = original[..56].to_vec();
        bytes.extend_from_slice(payload);
        bytes[16..24].copy_from_slice(&(payload.len() as u64).to_le_bytes());
        let digest = Sha256::digest(payload);
        bytes[24..56].copy_from_slice(&digest);
        Ok(bytes)
    }

    #[test]
    fn surface_mesh_round_trips_and_checks_payload_digest() -> Result<(), Box<dyn std::error::Error>>
    {
        let mesh = MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[1.0, 2.0, 3.0]; 3]],
        });
        let (mut bytes, digest) = encode_mesh_asset(&mesh)?;
        assert!(digest.starts_with("sha256:"));
        assert_eq!(decode_mesh_asset(&bytes)?, mesh);
        *bytes.last_mut().ok_or(MeshAssetError::InvalidLength)? ^= 1;
        assert_eq!(
            decode_mesh_asset(&bytes),
            Err(MeshAssetError::ChecksumMismatch)
        );
        Ok(())
    }

    #[test]
    fn volume_mesh_round_trips_and_rejects_invalid_connectivity()
    -> Result<(), Box<dyn std::error::Error>> {
        let mesh = MeshAsset::Volume(TetMesh {
            nodes: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            tets: vec![Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0,
            }],
            boundary: vec![SurfaceTriangle {
                nodes: [0, 1, 2],
                group: 0,
            }],
            region_count: 1,
            boundary_group_count: 1,
        });
        let (bytes, digest) = encode_mesh_asset(&mesh)?;
        assert_eq!(decode_mesh_asset(&bytes)?, mesh);
        assert_eq!(
            read_volume_asset_metadata(&bytes[..], bytes.len() as u64, &digest)?,
            VolumeAssetMetadata {
                tet_count: 1,
                region_count: 1,
                boundary_group_count: 1,
            }
        );
        assert_eq!(
            read_volume_asset_metadata(&bytes[..], bytes.len() as u64 + 1, &digest),
            Err(MeshAssetError::InvalidLength)
        );
        assert_eq!(
            read_volume_asset_metadata(&bytes[..], bytes.len() as u64, "unknown"),
            Err(MeshAssetError::ChecksumMismatch)
        );

        let mut decoder = zstd::stream::read::Decoder::new(&bytes[HEADER_SIZE..])?;
        let mut raw_payload = Vec::new();
        decoder.read_to_end(&mut raw_payload)?;
        // 固定头 32 B + 4 个 24 B 节点后是首个四面体的节点索引。
        raw_payload[128..132].copy_from_slice(&99_u32.to_le_bytes());
        let corrupted = sidecar_with_repacked_payload(&bytes, &raw_payload)?;
        assert_eq!(
            decode_mesh_asset(&corrupted),
            Err(MeshAssetError::InvalidMesh)
        );

        // 能够表示的数量也必须符合压缩数据的最大可能展开长度。
        raw_payload[8..16].copy_from_slice(&10_000_000_000u64.to_le_bytes());
        let excessive = sidecar_with_repacked_payload(&bytes, &raw_payload)?;
        let digest = format!("sha256:{:x}", Sha256::digest(&excessive[HEADER_SIZE..]));
        assert_eq!(
            read_volume_asset_metadata(&excessive[..], excessive.len() as u64, &digest),
            Err(MeshAssetError::InvalidLength),
        );
        Ok(())
    }

    #[test]
    fn zstd_sidecar_compresses_repeated_surface_data() -> Result<(), Box<dyn std::error::Error>> {
        let mesh = MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[1.0, 2.0, 3.0]; 3]; 1_000],
        });
        let (bytes, _) = encode_mesh_asset(&mesh)?;

        assert_eq!(bytes[14], super::ZSTD_CODEC);
        assert!(bytes.len() < 56 + 8 + 1_000 * 72);
        assert_eq!(decode_mesh_asset(&bytes)?, mesh);
        Ok(())
    }

    #[test]
    fn unsupported_version_is_reported() -> Result<(), Box<dyn std::error::Error>> {
        let (mut bytes, _) = encode_mesh_asset(&MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[0.0; 3]; 3]],
        }))?;
        bytes[8..12].copy_from_slice(&99_u32.to_le_bytes());
        assert_eq!(
            decode_mesh_asset(&bytes),
            Err(MeshAssetError::UnsupportedVersion(99))
        );
        Ok(())
    }

    #[test]
    fn unsupported_codec_is_reported() -> Result<(), Box<dyn std::error::Error>> {
        let (mut bytes, _) = encode_mesh_asset(&MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[0.0; 3]; 3]],
        }))?;
        bytes[14] = 99;

        assert_eq!(
            decode_mesh_asset(&bytes),
            Err(MeshAssetError::UnsupportedCodec(99))
        );
        Ok(())
    }

    #[test]
    fn decompressed_payload_must_match_mesh_count_exactly() -> Result<(), Box<dyn std::error::Error>>
    {
        let (bytes, _) = encode_mesh_asset(&MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[0.0; 3]; 3]],
        }))?;
        let mut decoder = zstd::stream::read::Decoder::new(&bytes[56..])?;
        let mut raw_payload = Vec::new();
        decoder.read_to_end(&mut raw_payload)?;

        raw_payload.push(0);
        let bytes = sidecar_with_repacked_payload(&bytes, &raw_payload)?;
        assert_eq!(
            decode_mesh_asset(&bytes),
            Err(MeshAssetError::InvalidLength)
        );
        Ok(())
    }

    #[test]
    fn truncated_zstd_frame_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
        let (original, _) = encode_mesh_asset(&MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[0.0; 3]; 3]],
        }))?;
        let mut truncated_payload = original[56..].to_vec();
        truncated_payload.pop();
        let bytes = sidecar_with_compressed_payload(&original, &truncated_payload)?;

        assert!(decode_mesh_asset(&bytes).is_err());
        Ok(())
    }

    #[test]
    fn zstd_output_read_ahead_preserves_error_priority() -> Result<(), Box<dyn std::error::Error>> {
        let (original, _) = encode_mesh_asset(&MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[0.0; 3]; 3]; 3],
        }))?;
        let mut raw = zstd::stream::decode_all(&original[HEADER_SIZE..])?;
        for (coordinate, expected) in [
            (0.0, MeshAssetError::CodecFailed),
            (f64::NAN, MeshAssetError::InvalidMesh),
        ] {
            raw[8..16].copy_from_slice(&coordinate.to_le_bytes());
            let mut encoder = zstd::stream::Encoder::new(Vec::new(), 3)?;
            encoder.include_checksum(true)?;
            encoder.write_all(&raw)?;
            let mut payload = encoder.finish()?;
            *payload.last_mut().ok_or(MeshAssetError::InvalidLength)? ^= 1;
            let sidecar = sidecar_with_compressed_payload(&original, &payload)?;

            assert_eq!(decode_mesh_asset(&sidecar), Err(expected));
        }
        Ok(())
    }

    #[test]
    fn element_count_larger_than_decompressed_data_is_rejected()
    -> Result<(), Box<dyn std::error::Error>> {
        let (original, _) = encode_mesh_asset(&MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[0.0; 3]; 3]],
        }))?;
        let mut decoder = zstd::stream::read::Decoder::new(&original[56..])?;
        let mut raw_payload = Vec::new();
        decoder.read_to_end(&mut raw_payload)?;
        raw_payload[..8].copy_from_slice(&2_u64.to_le_bytes());
        let bytes = sidecar_with_repacked_payload(&original, &raw_payload)?;

        assert_eq!(
            decode_mesh_asset(&bytes),
            Err(MeshAssetError::InvalidLength)
        );
        Ok(())
    }

    #[test]
    fn asset_larger_than_two_gib_is_not_rejected_by_format_policy()
    -> Result<(), Box<dyn std::error::Error>> {
        let (mut bytes, _) = encode_mesh_asset(&MeshAsset::Surface(SurfaceMesh {
            triangles: vec![[[0.0; 3]; 3]],
        }))?;
        let payload_size = (2_u64 * 1024 * 1024 * 1024).to_le_bytes();
        bytes[16..24].copy_from_slice(&payload_size);

        assert!(mesh_asset_encoded_len(&bytes[..56]).is_ok());
        assert_eq!(
            decode_mesh_asset(&bytes),
            Err(MeshAssetError::InvalidLength)
        );
        Ok(())
    }
}
