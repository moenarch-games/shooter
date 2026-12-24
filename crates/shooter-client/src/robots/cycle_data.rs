//! Mesh portion of the rigid clip format, read by both the asset bake and playback.
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, n: usize) -> &'a [u8] {
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        head
    }

    pub fn word(&mut self) -> [u8; 4] {
        self.take(4).try_into().unwrap()
    }

    pub fn count(&mut self) -> usize {
        u32::from_le_bytes(self.word()) as usize
    }

    pub fn xyz(&mut self) -> [f32; 3] {
        std::array::from_fn(|_| f32::from_le_bytes(self.word()))
    }

    /// The bake and the build read with it, the client only in its tests.
    #[allow(dead_code)]
    pub fn read_mesh(
        &mut self,
        mut vertex: impl FnMut([f32; 3], [f32; 3], [f32; 3]),
    ) -> ([f32; 3], Vec<u32>) {
        let emissive = self.xyz();
        for _ in 0..self.count() {
            vertex(self.xyz(), self.xyz(), self.xyz());
        }
        let indices = (0..self.count())
            .map(|_| u32::from_le_bytes(self.word()))
            .collect();
        (emissive, indices)
    }
}
