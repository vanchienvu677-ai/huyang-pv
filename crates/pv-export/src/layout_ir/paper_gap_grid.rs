//! 纸面避让打断的空间索引与候选遍历：均匀网格（64mm 格）+ 代际戳去重 +
//! [`MAX_GAP_WORK`] 工作量预算熔断。供 [`super::paper_gaps`] 打断器复用。

use super::paper::Rect2D;
use super::paper_gaps::{GapObstacles, MAX_GAP_WORK};

/// 空间索引网格边长（mm）：A0 图幅（1189×841）约 19×14 格
const GAP_GRID_CELL_MM: f64 = 64.0;

/// 均匀网格空间索引：障碍按包围盒散列进格，查询按矩形覆盖格收集候选（代际戳去重）
#[derive(Debug)]
pub(super) struct GapGrid {
    min_x: f64,
    min_y: f64,
    cols: usize,
    rows: usize,
    box_cells: Vec<Vec<u32>>,
    line_cells: Vec<Vec<u32>>,
}

impl GapGrid {
    /// 以全部障碍包围盒构建网格（空障碍集返回 `None`）
    #[must_use]
    pub(super) fn build(obs: &GapObstacles) -> Option<Self> {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for r in &obs.boxes {
            let (l, rr, b, t) = r.edges();
            min_x = min_x.min(l);
            min_y = min_y.min(b);
            max_x = max_x.max(rr);
            max_y = max_y.max(t);
        }
        for ln in &obs.lines {
            min_x = min_x.min(ln[0].min(ln[2]));
            min_y = min_y.min(ln[1].min(ln[3]));
            max_x = max_x.max(ln[0].max(ln[2]));
            max_y = max_y.max(ln[1].max(ln[3]));
        }
        if !min_x.is_finite() || !min_y.is_finite() {
            return None;
        }
        let cell = GAP_GRID_CELL_MM;
        let cols = (((max_x - min_x) / cell).ceil() as usize).clamp(1, 4096);
        let rows = (((max_y - min_y) / cell).ceil() as usize).clamp(1, 4096);
        let mut grid = Self {
            min_x,
            min_y,
            cols,
            rows,
            box_cells: vec![Vec::new(); cols * rows],
            line_cells: vec![Vec::new(); cols * rows],
        };
        for (idx, r) in obs.boxes.iter().enumerate() {
            grid.insert(idx as u32, &grid.ranges(r), true);
        }
        for (idx, ln) in obs.lines.iter().enumerate() {
            let rect = Rect2D::new(
                ln[0].min(ln[2]),
                ln[1].min(ln[3]),
                (ln[0] - ln[2]).abs(),
                (ln[1] - ln[3]).abs(),
            );
            grid.insert(idx as u32, &grid.ranges(&rect), false);
        }
        Some(grid)
    }

    /// 矩形覆盖的格索引范围（闭区间，夹到网格边界）
    fn ranges(&self, r: &Rect2D) -> (usize, usize, usize, usize) {
        let (l, rt, b, t) = r.edges();
        let c0 = (((l - self.min_x) / GAP_GRID_CELL_MM).floor() as isize)
            .clamp(0, self.cols as isize - 1);
        let c1 = (((rt - self.min_x) / GAP_GRID_CELL_MM).floor() as isize)
            .clamp(0, self.cols as isize - 1);
        let r0 = (((b - self.min_y) / GAP_GRID_CELL_MM).floor() as isize)
            .clamp(0, self.rows as isize - 1);
        let r1 = (((t - self.min_y) / GAP_GRID_CELL_MM).floor() as isize)
            .clamp(0, self.rows as isize - 1);
        (c0 as usize, c1 as usize, r0 as usize, r1 as usize)
    }

    fn insert(&mut self, idx: u32, range: &(usize, usize, usize, usize), is_box: bool) {
        let (c0, c1, r0, r1) = *range;
        for row in r0..=r1 {
            for col in c0..=c1 {
                let cells = if is_box {
                    &mut self.box_cells[row * self.cols + col]
                } else {
                    &mut self.line_cells[row * self.cols + col]
                };
                if cells.last() != Some(&idx) {
                    cells.push(idx);
                }
            }
        }
    }
}

/// 候选遍历的簿记状态（代际戳 / 工作量 / 熔断旗），收拢为参数对象避免超长参数列表
pub(super) struct GapWorkState<'a> {
    pub(super) stamp: &'a mut [u32],
    pub(super) epoch: &'a mut u32,
    pub(super) work: &'a mut usize,
    pub(super) exhausted: &'a mut bool,
}

/// 遍历与矩形相交的障碍候选（代际戳去重；工作量超预算即熔断并停止遍历）
pub(super) fn gather_candidates<F>(
    grid: &GapGrid,
    obs: &GapObstacles,
    state: &mut GapWorkState<'_>,
    rect: &Rect2D,
    mut f: F,
) where
    F: FnMut(bool, usize) -> bool,
{
    if *state.exhausted {
        return;
    }
    *state.epoch += 1;
    let cur_epoch = *state.epoch;
    let (c0, c1, r0, r1) = grid.ranges(rect);
    for row in r0..=r1 {
        for col in c0..=c1 {
            let cell_idx = row * grid.cols + col;
            for (is_box, cells) in [
                (true, &grid.box_cells[cell_idx]),
                (false, &grid.line_cells[cell_idx]),
            ] {
                for &idx in cells {
                    let slot = if is_box {
                        idx as usize
                    } else {
                        obs.boxes.len() + idx as usize
                    };
                    if slot >= state.stamp.len() || state.stamp[slot] == cur_epoch {
                        continue;
                    }
                    state.stamp[slot] = cur_epoch;
                    *state.work += 1;
                    if *state.work > MAX_GAP_WORK {
                        *state.exhausted = true;
                        return;
                    }
                    if !f(is_box, idx as usize) {
                        return;
                    }
                }
            }
        }
    }
}
