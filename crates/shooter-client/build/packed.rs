//! Store each distinct vector once per primitive, keyed by its exact float
//! bits. Adjacent vertices tend to reuse the same values or advance by one,
//! so delta streams compress well even with the site's usual HTTP encoding.
use std::{collections::HashMap, env, fs, path::PathBuf};

#[derive(Default)]
pub struct Bake(Vec<u8>);

impl Bake {
    pub fn count(&mut self, n: usize) {
        self.0.extend(u32::try_from(n).unwrap().to_le_bytes());
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    pub fn vectors<const N: usize>(&mut self, values: impl IntoIterator<Item = [f32; N]>) {
        let mut ids = HashMap::new();
        let mut order = Vec::new();
        let mut table = Vec::new();
        for value in values {
            let bits = value.map(f32::to_bits);
            let id = ids.entry(bits).or_insert_with(|| {
                let id = u32::try_from(table.len()).unwrap();
                table.push(bits);
                id
            });
            order.push(*id);
        }
        self.count(table.len());
        for value in table {
            for word in value {
                self.bytes(&word.to_le_bytes());
            }
        }
        self.indices(&order);
    }

    pub fn indices(&mut self, indices: &[u32]) {
        self.count(indices.len());
        let mut previous = 0;
        for &index in indices {
            let next = u16::try_from(index).expect("split embedded meshes above 65536 vertices");
            self.bytes(&next.wrapping_sub(previous).to_le_bytes());
            previous = next;
        }
    }

    pub fn write(self, name: &str) {
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
        fs::write(out.join(format!("{name}.packed")), self.0).unwrap();
    }
}
