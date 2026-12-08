//! Conservative YouTube theater bay detection. Input is an immutable BGRA view.
pub type Bay = [usize; 4];
const MIN_BAY: usize = 180;
const MIN_MARGIN: usize = 170;

pub struct Frame<'a> {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub bytes: &'a [u8],
}
impl Frame<'_> {
    pub fn valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.width <= 32768
            && self.height <= 32768
            && self.stride >= self.width * 4
            && self
                .stride
                .checked_mul(self.height)
                .is_some_and(|size| size <= self.bytes.len())
    }
    fn rgb(&self, x: usize, y: usize) -> [u8; 3] {
        let i = y * self.stride + x * 4;
        [self.bytes[i + 2], self.bytes[i + 1], self.bytes[i]]
    }
    fn dark(&self, x: usize, y: usize) -> bool {
        self.rgb(x, y).into_iter().max().unwrap() <= 8
    }
    fn lightness(&self, x: usize, y: usize) -> f64 {
        let [r, g, b] = self.rgb(x, y);
        r as f64 * 0.299 + g as f64 * 0.587 + b as f64 * 0.114
    }
    fn edges(&self, y: usize, step: usize) -> (usize, usize) {
        let mut left = 0;
        while left < self.width && self.dark(left, y) {
            left += step;
        }
        if left > 0 {
            left = (left + step - 1).min(self.width);
        }
        let mut right = 0;
        while right < self.width && self.dark(self.width - 1 - right, y) {
            right += step;
        }
        if right > 0 {
            right = (right + step - 1).min(self.width);
        }
        (left, right)
    }
    fn center_quality(&self, left: usize, right: usize, y: usize, samples: usize) -> (f64, f64) {
        let start = left + 3;
        let end = self.width.saturating_sub(right + 4);
        if end <= start {
            return (0., 0.);
        }
        let span = end - start;
        let count = samples.min(span).max(8);
        let (mut non_dark, mut total) = (0, 0.);
        for index in 0..count {
            let x = start + index * (span - 1) / (count - 1).max(1);
            total += self.lightness(x, y);
            non_dark += usize::from(!self.dark(x, y));
        }
        (non_dark as f64 / count as f64, total / count as f64)
    }
    fn row_player(&self, y: usize, left: usize, right: usize) -> bool {
        if left < MIN_MARGIN || right < MIN_MARGIN || left + right + MIN_BAY > self.width {
            return false;
        }
        for fraction in [0.2, 0.5, 0.8] {
            if !self.dark((left as f64 * fraction) as usize, y)
                || !self.dark(self.width - 1 - (right as f64 * fraction) as usize, y)
            {
                return false;
            }
        }
        let (fraction, average) = self.center_quality(left, right, y, 72);
        fraction >= 0.18 && average >= 18.
    }
    fn black_row(&self, y: usize) -> bool {
        let columns = (0..40).map(|i| 16 + round(i as f64 * (self.width - 33) as f64 / 39.));
        columns.filter(|&x| self.dark(x, y)).count() >= 38
    }
    fn dark_bay(&self) -> Option<Bay> {
        let (w, h) = (self.width, self.height);
        if w < 2 * MIN_BAY + 400 || h < 500 {
            return None;
        }
        let step = 2.max(h / 270);
        let rows: Vec<_> = (0..h)
            .step_by(step)
            .filter(|&y| self.black_row(y))
            .collect();
        let (mut top, mut bottom) = longest(&rows, 32.max(round(h as f64 * 0.06)))?;
        if bottom - top < 400.max(round(h as f64 * 0.40)) {
            return None;
        }
        let inside = rows.iter().filter(|&&y| top <= y && y <= bottom).count();
        if inside as f64 / ((bottom - top) as f64 / step as f64 + 1.) < 0.88 {
            return None;
        }
        while top > 0 && self.black_row(top - 1) {
            top -= 1;
        }
        while bottom + 1 < h && self.black_row(bottom + 1) {
            bottom += 1;
        }
        if top < 40 || top as f64 > h as f64 * 0.36 || bottom > h - 24 {
            return None;
        }
        if self.black_row(top - 12) || self.black_row(bottom + 12) {
            return None;
        }
        let height = bottom - top + 1;
        let right = ((w as f64 - height as f64 * 16. / 9.) / 2.).floor();
        if right < MIN_BAY as f64 {
            return None;
        }
        let right = right as usize;
        let (mut total, mut dark) = (0, 0);
        for y in (top + 8..bottom - 48).step_by(9) {
            for x in (w - right + 4..w - 16).step_by(11) {
                total += 1;
                dark += usize::from(self.dark(x, y));
            }
        }
        if total == 0 || (dark as f64) / (total as f64) < 0.97 {
            return None;
        }
        Some([w - right, top, right, height])
    }
    pub fn detect(&self) -> Option<Bay> {
        if !self.valid() {
            return None;
        }
        if let Some(bay) = self.dark_bay() {
            return Some(bay);
        }
        let (w, h) = (self.width, self.height);
        if w < 2 * MIN_MARGIN + MIN_BAY || h < 300 {
            return None;
        }
        let x_step = 1.max(w / 480);
        let y_step = 1.max(h / 300);
        let mut rows = Vec::new();
        let mut edges = Vec::new();
        for y in (0..h).step_by(y_step) {
            let (left, right) = self.edges(y, x_step);
            if left < MIN_MARGIN
                || right < MIN_MARGIN
                || left + right + MIN_BAY > w
                || !balanced(left, right)
            {
                continue;
            }
            let (quality, average) = self.center_quality(left, right, y, 36);
            if quality < 0.18 || average < 18. {
                continue;
            }
            rows.push(y);
            edges.push((left, right));
        }
        let gap = (y_step * 4).max((h as f64 * 0.05) as usize);
        let (start, end) = longest(&rows, gap)?;
        let selected: Vec<_> = rows
            .iter()
            .zip(&edges)
            .filter(|(y, _)| start <= **y && **y <= end)
            .map(|(_, edge)| *edge)
            .collect();
        if selected.is_empty()
            || selected.len() as f64 / ((((end - start) / y_step) + 1).max(1) as f64) < 0.78
        {
            return None;
        }
        let (mut lefts, mut rights) = (Vec::new(), Vec::new());
        for ratio in [0.18, 0.35, 0.50, 0.65, 0.82] {
            let y = round(start as f64 + (end - start) as f64 * ratio).min(h - 1);
            let (left, right) = self.edges(y, 1);
            if left >= MIN_MARGIN && right >= MIN_MARGIN {
                lefts.push(left);
                rights.push(right);
            }
        }
        if lefts.len() < 3 {
            lefts = selected.iter().map(|p| p.0).collect();
            rights = selected.iter().map(|p| p.1).collect();
        }
        let left = median(&mut lefts);
        let right = median(&mut rights);
        if left < MIN_MARGIN
            || right < MIN_MARGIN
            || !balanced(left, right)
            || left + right + MIN_BAY > w
        {
            return None;
        }
        let center = w - left - right;
        let candidate_height = end - start + y_step;
        if !ratio_ok(center, candidate_height) {
            return None;
        }
        let mut min_height = 260.max((h as f64 * 0.35) as usize);
        if h >= 800 {
            min_height = min_height.max(400);
        }
        if candidate_height < min_height {
            return None;
        }
        let good: Vec<_> = (start.saturating_sub(y_step * 2)..h.min(end + y_step * 3 + 1))
            .filter(|&y| self.row_player(y, left, right))
            .collect();
        let (top, bottom) = longest(&good, gap)?;
        let height = bottom - top + 1;
        let count = good
            .iter()
            .filter(|&&row| top <= row && row <= bottom)
            .count();
        if count as f64 / (height.max(1) as f64) < 0.78
            || height < min_height
            || !ratio_ok(center, height)
        {
            return None;
        }
        if [top, (top + bottom) / 2, bottom]
            .iter()
            .any(|&y| !self.row_player(y, left, right))
        {
            return None;
        }
        Some([w - right, top, right, height])
    }
    pub fn perimeter_clear(&self, bay: Bay) -> bool {
        if !self.valid() {
            return false;
        }
        let [x, y, w, h] = bay;
        if w < MIN_BAY
            || h < 100
            || x.checked_add(w).is_none_or(|r| r > self.width)
            || y.checked_add(h).is_none_or(|b| b > self.height)
        {
            return false;
        }
        let inset = 10.min(w / 12).min(h / 24).max(2);
        let (mut total, mut dark) = (0, 0);
        for xx in (x..x + w).step_by(1.max(w / 100)) {
            for yy in [y, y + inset - 1, y + h - 1, y + h - inset] {
                total += 1;
                dark += usize::from(self.dark(xx, yy));
            }
        }
        for yy in (y..y + h).step_by(1.max(h / 100)) {
            for xx in [x, x + inset - 1, x + w - 1, x + w - inset] {
                total += 1;
                dark += usize::from(self.dark(xx, yy));
            }
        }
        total > 0 && dark as f64 / total as f64 >= 0.90
    }
}
fn round(value: f64) -> usize {
    value.round_ties_even() as usize
}
fn balanced(left: usize, right: usize) -> bool {
    left.abs_diff(right) <= 16.max((0.14 * left.min(right) as f64) as usize)
}
fn ratio_ok(width: usize, height: usize) -> bool {
    (1.25..=2.40).contains(&(width as f64 / height.max(1) as f64))
}
fn median(values: &mut [usize]) -> usize {
    values.sort_unstable();
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        round((values[n / 2 - 1] + values[n / 2]) as f64 / 2.)
    }
}
fn longest(values: &[usize], gap: usize) -> Option<(usize, usize)> {
    let &first = values.first()?;
    let (mut best_start, mut best_end, mut start, mut previous) = (first, first, first, first);
    for &value in &values[1..] {
        if value - previous > gap {
            if previous - start > best_end - best_start {
                best_start = start;
                best_end = previous;
            }
            start = value;
        }
        previous = value;
    }
    if previous - start > best_end - best_start {
        best_start = start;
        best_end = previous;
    }
    Some((best_start, best_end))
}
