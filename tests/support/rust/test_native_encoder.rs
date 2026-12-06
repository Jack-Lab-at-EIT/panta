//! 在交换层的派发边界替换原生编解码库，保留实际的工程发布事务。

use super::NativeEncoder;
use std::io;

type Step<'a> = dyn Fn(&[u8]) -> io::Result<&'static [u8]> + 'a;
type FillVtu<'a> = dyn Fn(&[u8], f64, u64) -> io::Result<&'static [u8]> + 'a;

#[derive(Default)]
pub(crate) struct TestNativeEncoder<'a> {
    pub(crate) step: Option<&'a Step<'a>>,
    pub(crate) fill_vtu: Option<&'a FillVtu<'a>>,
}

impl NativeEncoder for TestNativeEncoder<'_> {
    type Encoded = &'static [u8];

    fn encode_step(&self, brep: &[u8]) -> io::Result<Self::Encoded> {
        self.step
            .ok_or_else(|| io::Error::other("unexpected STEP conversion"))?(brep)
    }

    fn encode_fill_vtu(
        &self,
        source: &[u8],
        time_s: f64,
        mesh_revision: u64,
    ) -> io::Result<Self::Encoded> {
        self.fill_vtu
            .ok_or_else(|| io::Error::other("unexpected Fill frame conversion"))?(
            source,
            time_s,
            mesh_revision,
        )
    }
}
