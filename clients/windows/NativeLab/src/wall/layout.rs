// 依照 WPF 的黄金比例错行与视口零重复互质格点从世界坐标映射到唱片池。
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

/// 统计格点位移 k 在 cols × rows 可见视口窗口内产生同图碰撞的偏移向量个数（0 表示视口严格零重复）。
fn viewport_collisions(k: i64, n: i64, cols: i64, rows: i64) -> usize {
    let mut collisions = 0usize;
    for dr in 0..rows {
        for dc in -(cols - 1)..cols {
            if dr == 0 && dc <= 0 {
                continue;
            }
            if (dr * k + dc).rem_euclid(n) == 0 {
                collisions += 1;
            }
        }
    }
    collisions
}

/// 计算位移 k 对应的最短格点重复距离平方，保证小池兜底时同类封面尽可能远距排布且绝不紧邻。
fn min_repeat_dist_sq(k: i64, n: i64) -> i64 {
    let mut best = n * n;
    let max_dr = (n as f64).sqrt().ceil() as i64 + 2;
    for dr in 1..=max_dr.min(n - 1) {
        let r = (dr * k).rem_euclid(n);
        let dc = r.min(n - r);
        let d2 = dr * dr + dc * dc;
        if d2 < best {
            best = d2;
        }
    }
    best
}

fn multiplier_for_viewport(n: u32, seed: u32, cols: usize, rows: usize) -> u32 {
    if n <= 1 {
        return 0;
    }
    if n <= 3 {
        return 1;
    }
    if n <= 6 {
        return 2;
    }
    let n64 = n as i64;
    let w = (cols.max(1) as i64).min(n64);
    let h = (rows.max(1) as i64).min(n64);
    let start = mix(seed, 31, 7, 13) % (n - 2);
    let mut best_k = w.clamp(1, n64 - 1) as u32;
    let mut best_key = (usize::MAX, 0i64);
    for i in 0..(n - 2) {
        let k = 1 + (start + i) % (n - 2);
        let k64 = k as i64;
        let collisions = viewport_collisions(k64, n64, w, h);
        let dist2 = min_repeat_dist_sq(k64, n64);
        // 优先视口零重复（collisions 最小），同档下优先最短重复距离最大。
        if collisions < best_key.0 || (collisions == best_key.0 && dist2 > best_key.1) {
            best_key = (collisions, dist2);
            best_k = k;
        }
    }
    best_k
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
    #[cfg(test)]
    pub(super) fn new(seed: u32, count: usize) -> Self {
        Self::new_for_viewport(seed, count, 9, 6)
    }

    pub(super) fn new_for_viewport(seed: u32, count: usize, cols: usize, rows: usize) -> Self {
        let n = count.max(1) as u32;
        let step = coprime(n, seed);
        let k = multiplier_for_viewport(n, seed, cols, rows);
        Self {
            base: (mix(seed, 0x51f2a9, 1, 7) % n) as i64,
            row: ((k as u64 * step as u64) % n as u64) as i64,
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

    #[test]
    fn viewport_grid_has_zero_repeats_when_pool_covers_screen() {
        for (cols, rows, pool) in [(9, 6, 54), (9, 7, 64), (11, 7, 80)] {
            for seed in [0, 1, 7, 42] {
                let grid = Lattice::new_for_viewport(seed, pool, cols, rows);
                let mut seen = std::collections::HashSet::new();
                for r in -2..(-2 + rows as i32) {
                    for c in 5..(5 + cols as i32) {
                        let id = grid.at((r, c));
                        assert!(
                            seen.insert(id),
                            "seed={seed} pool={pool} ({cols}x{rows}) 在 ({r},{c}) 发生同屏重复 id={id}"
                        );
                    }
                }
            }
        }
    }
}
