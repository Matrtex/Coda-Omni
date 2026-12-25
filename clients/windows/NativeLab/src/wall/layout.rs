// 依照 WPF 的黄金比例错行和互质步距从世界坐标映射到唱片池。
pub(super) const TILE: f32 = 164.;
pub(super) type Cell = (i32, i32);

pub(super) fn offset(row: i32, seed: u32) -> f32 {
    let raw = row as f64 * 0.38196601125 + seed as f64 * 0.2718281828;
    ((raw - raw.floor()) * TILE as f64) as f32
}

fn mix(x: u32, y: u32, i: u32, seed: u32) -> u32 {
    let mut h = x
        .wrapping_mul(374761393)
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(i.wrapping_mul(2246822519))
        .wrapping_add(seed.wrapping_mul(3266489917));
    h ^= h >> 13;
    h = h.wrapping_mul(1274126177);
    h ^ (h >> 16)
}

fn multiplier(n: u32, seed: u32) -> u32 {
    if n <= 3 {
        return 1;
    }
    if n <= 6 {
        return 2;
    }
    let start = mix(seed, 31, 7, 13) % (n - 5);
    for i in 0..n {
        let k = 3 + (start + i) % (n - 5);
        let double = (2 * k) % n;
        if double > 1 && double != n - 1 {
            return k;
        }
    }
    4.min(n - 2)
}

fn coprime(n: u32, seed: u32) -> u32 {
    if n <= 2 {
        return 1;
    }
    let mut step = (((mix(seed, 19, 3, 11) % n) | 1) % n).clamp(1, n - 1);
    for _ in 0..n {
        let (mut a, mut b) = (step, n);
        while b > 0 {
            (a, b) = (b, a % b);
        }
        if a == 1 {
            return step;
        }
        step = ((step + 1) % n).max(1);
    }
    1
}

pub(super) struct Lattice {
    base: i64,
    row: i64,
    column: i64,
    count: i64,
}
impl Lattice {
    pub(super) fn new(seed: u32, count: usize) -> Self {
        let n = count.max(1) as u32;
        let step = coprime(n, seed);
        Self {
            base: (mix(seed, 0x51f2a9, 1, 7) % n) as i64,
            row: ((multiplier(n, seed) * step) % n) as i64,
            column: step as i64,
            count: n as i64,
        }
    }
    pub(super) fn at(&self, cell: Cell) -> usize {
        (self.base + cell.0 as i64 * self.row + cell.1 as i64 * self.column).rem_euclid(self.count)
            as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negative_rows_and_seeds_preserve_distinct_neighbors() {
        assert!((offset(-1, 0) - 101.357574).abs() < 0.001);
        for seed in [0, 1, 20, 536] {
            for n in [12, 13, 16, 24, 47, 64, 103, 240] {
                let grid = Lattice::new(seed, n);
                for y in -16..16 {
                    let id = grid.at((y, 3));
                    assert_ne!(id, grid.at((y, 4)));
                    for x in 2..5 {
                        assert_ne!(id, grid.at((y + 1, x)));
                    }
                }
            }
        }
    }
}
