// Ported from V8's third_party/v8/builtins/array-sort.tq, itself derived from CPython's Objects/listobject.c.
// Copyright (c) 2001-2018 Python Software Foundation; All Rights Reserved (LICENSES/Python.txt).
// Changes: translated from Torque to Rust; sorts a slice through an index array instead of a JavaScript object.

//! `Array.prototype.sort(comparefn)` as V8 runs it, ported comparison-for-comparison from Torque.
//!
//! * V8 13.6 (Node 24): third_party/v8/builtins/array-sort.tq = TimSort (CPython listsort): ComputeMinRunLength,
//!   MergeCollapse run-length invariants, MergeForceCollapse.
//! * V8 15.8 (Edge 158): the same file rewritten as PowerSort (CPython 3.13): arrays shorter than
//!   `JSArray::kMaxInlineSortLength` are sorted by one BinaryInsertionSort, otherwise balanced minruns
//!   (CPython minrun_next) and NodePower-driven merging.
//!
//! Shared by both: CountAndMakeRun, BinaryInsertionSort, MergeAt, GallopLeft/Right, MergeLow/High with the
//! min_gallop adaptation (kMinGallopWins = 7). A comparator result of NaN counts as +0 (SortCompareUserFn).
//!
//! The work array holds indices into the caller's slice, so the comparator always sees the original elements;
//! the final permutation is applied in place (no `Clone` bound).

const MIN_GALLOP_WINS: isize = 7;
/// JSArray::kMaxInlineSortLength (V8 15.8): below this length the whole array is one BinaryInsertionSort.
const MAX_BINARY_INSERTION_SORT_LENGTH_15: isize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ver {
    V13,
    V15,
}

struct State<'a, T, F: FnMut(&T, &T) -> f64> {
    v: &'a [T],
    cmp: F,
    work: Vec<usize>,
    temp: Vec<usize>,
    min_gallop: isize,
    runs: Vec<(isize, isize)>, // (base, length)
    powers: Vec<isize>,
}

impl<'a, T, F: FnMut(&T, &T) -> f64> State<'a, T, F> {
    #[inline]
    fn compare(&mut self, x: usize, y: usize) -> f64 {
        let r = (self.cmp)(&self.v[x], &self.v[y]);
        if r.is_nan() {
            0.0
        } else {
            r
        }
    }

    fn binary_insertion_sort(&mut self, low: isize, start_arg: isize, high: isize) {
        let mut start = if low == start_arg { start_arg + 1 } else { start_arg };
        while start < high {
            let mut left = low;
            let mut right = start;
            let pivot = self.work[right as usize];
            while left < right {
                let mid = left + ((right - left) >> 1);
                let order = self.compare(pivot, self.work[mid as usize]);
                if order < 0.0 {
                    right = mid;
                } else {
                    left = mid + 1;
                }
            }
            let (l, s) = (left as usize, start as usize);
            self.work.copy_within(l..s, l + 1);
            self.work[l] = pivot;
            start += 1;
        }
    }

    fn count_and_make_run(&mut self, low_arg: isize, high: isize) -> isize {
        let low = low_arg + 1;
        if low == high {
            return 1;
        }
        let mut run_length = 2;
        let element_low = self.work[low as usize];
        let element_low_pred = self.work[(low - 1) as usize];
        let mut order = self.compare(element_low, element_low_pred);
        let is_descending = order < 0.0;
        let mut previous = element_low;
        let mut idx = low + 1;
        while idx < high {
            let current = self.work[idx as usize];
            order = self.compare(current, previous);
            if is_descending {
                if order >= 0.0 {
                    break;
                }
            } else if order < 0.0 {
                break;
            }
            previous = current;
            run_length += 1;
            idx += 1;
        }
        if is_descending {
            self.work[low_arg as usize..(low_arg + run_length) as usize].reverse();
        }
        run_length
    }

    /// GallopLeft over `array` (work array if `in_temp` is false, temp array otherwise).
    fn gallop_left(&mut self, in_temp: bool, key: usize, base: isize, length: isize, hint: isize) -> isize {
        let mut last_ofs: isize = 0;
        let mut offset: isize = 1;
        let at = |s: &Self, i: isize| {
            if in_temp {
                s.temp[i as usize]
            } else {
                s.work[i as usize]
            }
        };
        let base_hint = at(self, base + hint);
        let mut order = self.compare(base_hint, key);
        if order < 0.0 {
            let max_ofs = length - hint;
            while offset < max_ofs {
                let e = at(self, base + hint + offset);
                order = self.compare(e, key);
                if order >= 0.0 {
                    break;
                }
                last_ofs = offset;
                offset = (offset << 1) + 1;
                if offset <= 0 {
                    offset = max_ofs;
                }
            }
            if offset > max_ofs {
                offset = max_ofs;
            }
            last_ofs += hint;
            offset += hint;
        } else {
            let max_ofs = hint + 1;
            while offset < max_ofs {
                let e = at(self, base + hint - offset);
                order = self.compare(e, key);
                if order < 0.0 {
                    break;
                }
                last_ofs = offset;
                offset = (offset << 1) + 1;
                if offset <= 0 {
                    offset = max_ofs;
                }
            }
            if offset > max_ofs {
                offset = max_ofs;
            }
            let tmp = last_ofs;
            last_ofs = hint - offset;
            offset = hint - tmp;
        }
        last_ofs += 1;
        while last_ofs < offset {
            let m = last_ofs + ((offset - last_ofs) >> 1);
            let e = at(self, base + m);
            order = self.compare(e, key);
            if order < 0.0 {
                last_ofs = m + 1;
            } else {
                offset = m;
            }
        }
        offset
    }

    fn gallop_right(&mut self, in_temp: bool, key: usize, base: isize, length: isize, hint: isize) -> isize {
        let mut last_ofs: isize = 0;
        let mut offset: isize = 1;
        let at = |s: &Self, i: isize| {
            if in_temp {
                s.temp[i as usize]
            } else {
                s.work[i as usize]
            }
        };
        let base_hint = at(self, base + hint);
        let mut order = self.compare(key, base_hint);
        if order < 0.0 {
            let max_ofs = hint + 1;
            while offset < max_ofs {
                let e = at(self, base + hint - offset);
                order = self.compare(key, e);
                if order >= 0.0 {
                    break;
                }
                last_ofs = offset;
                offset = (offset << 1) + 1;
                if offset <= 0 {
                    offset = max_ofs;
                }
            }
            if offset > max_ofs {
                offset = max_ofs;
            }
            let tmp = last_ofs;
            last_ofs = hint - offset;
            offset = hint - tmp;
        } else {
            let max_ofs = length - hint;
            while offset < max_ofs {
                let e = at(self, base + hint + offset);
                order = self.compare(key, e);
                if order < 0.0 {
                    break;
                }
                last_ofs = offset;
                offset = (offset << 1) + 1;
                if offset <= 0 {
                    offset = max_ofs;
                }
            }
            if offset > max_ofs {
                offset = max_ofs;
            }
            last_ofs += hint;
            offset += hint;
        }
        last_ofs += 1;
        while last_ofs < offset {
            let m = last_ofs + ((offset - last_ofs) >> 1);
            let e = at(self, base + m);
            order = self.compare(key, e);
            if order < 0.0 {
                offset = m;
            } else {
                last_ofs = m + 1;
            }
        }
        offset
    }

    fn merge_at(&mut self, i: usize) {
        let stack_size = self.runs.len();
        let (mut base_a, mut length_a) = self.runs[i];
        let (base_b, mut length_b) = self.runs[i + 1];
        self.runs[i].1 = length_a + length_b;
        if i + 3 == stack_size {
            self.runs[i + 1] = self.runs[i + 2];
        }
        self.runs.pop();

        let key_right = self.work[base_b as usize];
        let k = self.gallop_right(false, key_right, base_a, length_a, 0);
        base_a += k;
        length_a -= k;
        if length_a == 0 {
            return;
        }
        let key_left = self.work[(base_a + length_a - 1) as usize];
        length_b = self.gallop_left(false, key_left, base_b, length_b, length_b - 1);
        if length_b == 0 {
            return;
        }
        if length_a <= length_b {
            self.merge_low(base_a, length_a, base_b, length_b);
        } else {
            self.merge_high(base_a, length_a, base_b, length_b);
        }
    }

    #[inline]
    fn copy_w2w(&mut self, src: isize, dst: isize, len: isize) {
        let (s, d, l) = (src as usize, dst as usize, len as usize);
        self.work.copy_within(s..s + l, d);
    }
    #[inline]
    fn copy_t2w(&mut self, src: isize, dst: isize, len: isize) {
        let (s, d, l) = (src as usize, dst as usize, len as usize);
        self.work[d..d + l].copy_from_slice(&self.temp[s..s + l]);
    }

    fn merge_low(&mut self, base_a: isize, length_a_arg: isize, base_b: isize, length_b_arg: isize) {
        let mut length_a = length_a_arg;
        let mut length_b = length_b_arg;
        self.temp.clear();
        self.temp
            .extend_from_slice(&self.work[base_a as usize..(base_a + length_a) as usize]);

        let mut dest = base_a;
        let mut cursor_temp: isize = 0;
        let mut cursor_b = base_b;

        self.work[dest as usize] = self.work[cursor_b as usize];
        dest += 1;
        cursor_b += 1;

        enum Exit {
            Succeed,
            CopyB,
        }
        let exit = 'outer: {
            length_b -= 1;
            if length_b == 0 {
                break 'outer Exit::Succeed;
            }
            if length_a == 1 {
                break 'outer Exit::CopyB;
            }
            let mut min_gallop = self.min_gallop;
            loop {
                let mut wins_a: isize = 0;
                let mut wins_b: isize = 0;
                loop {
                    let order = self.compare(self.work[cursor_b as usize], self.temp[cursor_temp as usize]);
                    if order < 0.0 {
                        self.work[dest as usize] = self.work[cursor_b as usize];
                        dest += 1;
                        cursor_b += 1;
                        wins_b += 1;
                        length_b -= 1;
                        wins_a = 0;
                        if length_b == 0 {
                            break 'outer Exit::Succeed;
                        }
                        if wins_b >= min_gallop {
                            break;
                        }
                    } else {
                        self.work[dest as usize] = self.temp[cursor_temp as usize];
                        dest += 1;
                        cursor_temp += 1;
                        wins_a += 1;
                        length_a -= 1;
                        wins_b = 0;
                        if length_a == 1 {
                            break 'outer Exit::CopyB;
                        }
                        if wins_a >= min_gallop {
                            break;
                        }
                    }
                }
                min_gallop += 1;
                let mut first = true;
                while wins_a >= MIN_GALLOP_WINS || wins_b >= MIN_GALLOP_WINS || first {
                    first = false;
                    min_gallop = (min_gallop - 1).max(1);
                    self.min_gallop = min_gallop;

                    let key = self.work[cursor_b as usize];
                    wins_a = self.gallop_right(true, key, cursor_temp, length_a, 0);
                    if wins_a > 0 {
                        self.copy_t2w(cursor_temp, dest, wins_a);
                        dest += wins_a;
                        cursor_temp += wins_a;
                        length_a -= wins_a;
                        if length_a == 1 {
                            break 'outer Exit::CopyB;
                        }
                        if length_a == 0 {
                            break 'outer Exit::Succeed;
                        }
                    }
                    self.work[dest as usize] = self.work[cursor_b as usize];
                    dest += 1;
                    cursor_b += 1;
                    length_b -= 1;
                    if length_b == 0 {
                        break 'outer Exit::Succeed;
                    }

                    let key = self.temp[cursor_temp as usize];
                    wins_b = self.gallop_left(false, key, cursor_b, length_b, 0);
                    if wins_b > 0 {
                        self.copy_w2w(cursor_b, dest, wins_b);
                        dest += wins_b;
                        cursor_b += wins_b;
                        length_b -= wins_b;
                        if length_b == 0 {
                            break 'outer Exit::Succeed;
                        }
                    }
                    self.work[dest as usize] = self.temp[cursor_temp as usize];
                    dest += 1;
                    cursor_temp += 1;
                    length_a -= 1;
                    if length_a == 1 {
                        break 'outer Exit::CopyB;
                    }
                }
                min_gallop += 1;
                self.min_gallop = min_gallop;
            }
        };
        match exit {
            Exit::Succeed => {
                if length_a > 0 {
                    self.copy_t2w(cursor_temp, dest, length_a);
                }
            }
            Exit::CopyB => {
                self.copy_w2w(cursor_b, dest, length_b);
                self.work[(dest + length_b) as usize] = self.temp[cursor_temp as usize];
            }
        }
    }

    fn merge_high(&mut self, base_a: isize, length_a_arg: isize, base_b: isize, length_b_arg: isize) {
        let mut length_a = length_a_arg;
        let mut length_b = length_b_arg;
        self.temp.clear();
        self.temp
            .extend_from_slice(&self.work[base_b as usize..(base_b + length_b) as usize]);

        let mut dest = base_b + length_b - 1;
        let mut cursor_temp = length_b - 1;
        let mut cursor_a = base_a + length_a - 1;

        self.work[dest as usize] = self.work[cursor_a as usize];
        dest -= 1;
        cursor_a -= 1;

        enum Exit {
            Succeed,
            CopyA,
        }
        let exit = 'outer: {
            length_a -= 1;
            if length_a == 0 {
                break 'outer Exit::Succeed;
            }
            if length_b == 1 {
                break 'outer Exit::CopyA;
            }
            let mut min_gallop = self.min_gallop;
            loop {
                let mut wins_a: isize = 0;
                let mut wins_b: isize = 0;
                loop {
                    let order = self.compare(self.temp[cursor_temp as usize], self.work[cursor_a as usize]);
                    if order < 0.0 {
                        self.work[dest as usize] = self.work[cursor_a as usize];
                        dest -= 1;
                        cursor_a -= 1;
                        wins_a += 1;
                        length_a -= 1;
                        wins_b = 0;
                        if length_a == 0 {
                            break 'outer Exit::Succeed;
                        }
                        if wins_a >= min_gallop {
                            break;
                        }
                    } else {
                        self.work[dest as usize] = self.temp[cursor_temp as usize];
                        dest -= 1;
                        cursor_temp -= 1;
                        wins_b += 1;
                        length_b -= 1;
                        wins_a = 0;
                        if length_b == 1 {
                            break 'outer Exit::CopyA;
                        }
                        if wins_b >= min_gallop {
                            break;
                        }
                    }
                }
                min_gallop += 1;
                let mut first = true;
                while wins_a >= MIN_GALLOP_WINS || wins_b >= MIN_GALLOP_WINS || first {
                    first = false;
                    min_gallop = (min_gallop - 1).max(1);
                    self.min_gallop = min_gallop;

                    let key = self.temp[cursor_temp as usize];
                    let k = self.gallop_right(false, key, base_a, length_a, length_a - 1);
                    wins_a = length_a - k;
                    if wins_a > 0 {
                        dest -= wins_a;
                        cursor_a -= wins_a;
                        self.copy_w2w(cursor_a + 1, dest + 1, wins_a);
                        length_a -= wins_a;
                        if length_a == 0 {
                            break 'outer Exit::Succeed;
                        }
                    }
                    self.work[dest as usize] = self.temp[cursor_temp as usize];
                    dest -= 1;
                    cursor_temp -= 1;
                    length_b -= 1;
                    if length_b == 1 {
                        break 'outer Exit::CopyA;
                    }

                    let key = self.work[cursor_a as usize];
                    let k = self.gallop_left(true, key, 0, length_b, length_b - 1);
                    wins_b = length_b - k;
                    if wins_b > 0 {
                        dest -= wins_b;
                        cursor_temp -= wins_b;
                        self.copy_t2w(cursor_temp + 1, dest + 1, wins_b);
                        length_b -= wins_b;
                        if length_b == 1 {
                            break 'outer Exit::CopyA;
                        }
                        if length_b == 0 {
                            break 'outer Exit::Succeed;
                        }
                    }
                    self.work[dest as usize] = self.work[cursor_a as usize];
                    dest -= 1;
                    cursor_a -= 1;
                    length_a -= 1;
                    if length_a == 0 {
                        break 'outer Exit::Succeed;
                    }
                }
                min_gallop += 1;
                self.min_gallop = min_gallop;
            }
        };
        match exit {
            Exit::Succeed => {
                if length_b > 0 {
                    self.copy_t2w(0, dest - (length_b - 1), length_b);
                }
            }
            Exit::CopyA => {
                dest -= length_a;
                cursor_a -= length_a;
                self.copy_w2w(cursor_a + 1, dest + 1, length_a);
                self.work[dest as usize] = self.temp[cursor_temp as usize];
            }
        }
    }

    // ------------------------------------------------------------ V8 13.6 TimSort driver
    fn run_invariant_established(&self, n: isize) -> bool {
        if n < 2 {
            return true;
        }
        let n = n as usize;
        self.runs[n - 2].1 > self.runs[n - 1].1 + self.runs[n].1
    }

    fn merge_collapse(&mut self) {
        while self.runs.len() > 1 {
            let mut n = self.runs.len() as isize - 2;
            if !self.run_invariant_established(n + 1) || !self.run_invariant_established(n) {
                if self.runs[(n - 1) as usize].1 < self.runs[(n + 1) as usize].1 {
                    n -= 1;
                }
                self.merge_at(n as usize);
            } else if self.runs[n as usize].1 <= self.runs[(n + 1) as usize].1 {
                self.merge_at(n as usize);
            } else {
                break;
            }
        }
    }

    fn merge_force_collapse(&mut self) {
        while self.runs.len() > 1 {
            let mut n = self.runs.len() - 2;
            if n > 0 && self.runs[n - 1].1 < self.runs[n + 1].1 {
                n -= 1;
            }
            self.merge_at(n);
        }
    }

    fn timsort(&mut self, length: isize) {
        if length < 2 {
            return;
        }
        let mut remaining = length;
        let mut low: isize = 0;
        let min_run = {
            let mut n = remaining;
            let mut r = 0;
            while n >= 64 {
                r |= n & 1;
                n >>= 1;
            }
            n + r
        };
        while remaining != 0 {
            let mut cur = self.count_and_make_run(low, low + remaining);
            if cur < min_run {
                let forced = min_run.min(remaining);
                self.binary_insertion_sort(low, low + cur, low + forced);
                cur = forced;
            }
            self.runs.push((low, cur));
            self.merge_collapse();
            low += cur;
            remaining -= cur;
        }
        self.merge_force_collapse();
    }

    // ------------------------------------------------------------ V8 15.8 PowerSort driver
    fn node_power(s1: isize, n1: isize, n2: isize, n: isize) -> isize {
        let a = 2 * s1 as i64 + n1 as i64;
        let b = a + n1 as i64 + n2 as i64;
        let n = n as i64;
        let a32 = (((a << 30) / n) as i32) as u32;
        let b32 = (((b << 30) / n) as i32) as u32;
        (a32 ^ b32).leading_zeros() as isize
    }

    fn powersort(&mut self, length: isize) {
        if length < 2 {
            return;
        }
        let mut remaining = length;
        let mut mr_step = length;
        let mut mr_mask: isize = 0;
        while mr_step >= 64 {
            mr_step >>= 1;
            mr_mask = (mr_mask << 1) | 1;
        }
        let mr_remainder = length & mr_mask;
        let mr_threshold = mr_mask + 1;
        let mut mr_accum: isize = 0;
        let mut low: isize = 0;
        self.powers.clear();
        while remaining != 0 {
            mr_accum += mr_remainder;
            let mut min_run = mr_step;
            if mr_accum >= mr_threshold {
                mr_accum -= mr_threshold;
                min_run += 1;
            }
            let mut cur = self.count_and_make_run(low, low + remaining);
            if cur < min_run {
                let forced = min_run.min(remaining);
                self.binary_insertion_sort(low, low + cur, low + forced);
                cur = forced;
            }
            let mut stack_size = self.runs.len();
            if stack_size == 0 {
                self.runs.push((low, cur));
            } else {
                let (prev_base, prev_len) = self.runs[stack_size - 1];
                let p = Self::node_power(prev_base, prev_len, cur, length);
                while stack_size > 1 && self.powers[stack_size - 2] > p {
                    self.merge_at(stack_size - 2);
                    stack_size = self.runs.len();
                }
                // pending_powers[stack_size - 1] = p (slots above are stale, as in V8)
                if self.powers.len() < stack_size {
                    self.powers.resize(stack_size, 0);
                }
                self.powers[stack_size - 1] = p;
                self.runs.push((low, cur));
            }
            low += cur;
            remaining -= cur;
        }
        self.merge_force_collapse();
    }
}

fn sort_impl<T, F: FnMut(&T, &T) -> f64>(v: &mut [T], cmp: F, ver: Ver) {
    let n = v.len();
    if n < 2 {
        return;
    }
    let mut perm = {
        let mut st = State {
            v: &*v,
            cmp,
            work: (0..n).collect(),
            temp: Vec::new(),
            min_gallop: MIN_GALLOP_WINS,
            runs: Vec::with_capacity(85),
            powers: Vec::new(),
        };
        match ver {
            Ver::V13 => st.timsort(n as isize),
            Ver::V15 => {
                if (n as isize) < MAX_BINARY_INSERTION_SORT_LENGTH_15 {
                    st.binary_insertion_sort(0, 0, n as isize);
                } else {
                    st.powersort(n as isize);
                }
            }
        }
        st.work
    };
    // Apply the permutation in place: new[k] = old[perm[k]].
    for i in 0..n {
        let mut cur = i;
        while perm[cur] != i {
            let nxt = perm[cur];
            v.swap(cur, nxt);
            perm[cur] = cur;
            cur = nxt;
        }
        perm[cur] = cur;
    }
}

/// `Array.prototype.sort(cmp)` of V8 13.6 (TimSort).
pub fn sort_v8_13<T, F: FnMut(&T, &T) -> f64>(v: &mut [T], cmp: F) {
    sort_impl(v, cmp, Ver::V13)
}

/// `Array.prototype.sort(cmp)` of V8 15.8 (PowerSort).
pub fn sort_v8_15<T, F: FnMut(&T, &T) -> f64>(v: &mut [T], cmp: F) {
    sort_impl(v, cmp, Ver::V15)
}
