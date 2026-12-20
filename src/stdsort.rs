//! `std::sort` of the two C++ libraries V8 is built with on Windows: Microsoft's STL (Node.js) and LLVM's libc++ (Chromium).
//!
//! Neither is stable, so they leave equal elements in an order of their own. For numbers that only shows in NaNs with
//! different bits, which compare as equal.

pub type Less<T> = fn(&T, &T) -> bool;

// Copyright (c) Microsoft Corporation. SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
/// Microsoft STL, `stl/inc/algorithm`: insertion sort, quicksort with a three-way partition, heap sort as a fallback.
pub mod msvc {
    use super::Less;

    pub fn sort<T: Copy>(v: &mut [T], less: Less<T>) {
        let ideal = v.len();
        sort_unchecked(v, ideal, less);
    }

    fn sort_unchecked<T: Copy>(mut v: &mut [T], mut ideal: usize, less: Less<T>) {
        loop {
            if v.len() <= 32 {
                return insertion_sort(v, less);
            }
            if ideal == 0 {
                return heap_sort(v, less);
            }
            let (a, b) = partition(v, less);
            ideal = (ideal >> 1) + (ideal >> 2);
            let (low, rest) = v.split_at_mut(a);
            let high = &mut rest[b - a..];
            // recurse into the smaller part
            if low.len() < high.len() {
                sort_unchecked(low, ideal, less);
                v = high;
            } else {
                sort_unchecked(high, ideal, less);
                v = low;
            }
        }
    }

    /// Stable, so any insertion sort will do.
    fn insertion_sort<T: Copy>(v: &mut [T], less: Less<T>) {
        for i in 1..v.len() {
            let x = v[i];
            let mut hole = i;
            while hole > 0 && less(&x, &v[hole - 1]) {
                v[hole] = v[hole - 1];
                hole -= 1;
            }
            v[hole] = x;
        }
    }

    fn med3<T: Copy>(v: &mut [T], a: usize, b: usize, c: usize, less: Less<T>) {
        if less(&v[b], &v[a]) {
            v.swap(b, a);
        }
        if less(&v[c], &v[b]) {
            v.swap(c, b);
            if less(&v[b], &v[a]) {
                v.swap(b, a);
            }
        }
    }

    /// Returns the range of the elements equal to the pivot.
    fn partition<T: Copy>(v: &mut [T], less: Less<T>) -> (usize, usize) {
        let (mid, last, end) = (v.len() >> 1, v.len() - 1, v.len());
        if last > 40 {
            let step = (last + 1) >> 3;
            med3(v, 0, step, 2 * step, less);
            med3(v, mid - step, mid, mid + step, less);
            med3(v, last - 2 * step, last - step, last, less);
            med3(v, step, mid, last - step, less);
        } else {
            med3(v, 0, mid, last, less);
        }
        let equal = |v: &[T], a: usize, b: usize| !less(&v[a], &v[b]) && !less(&v[b], &v[a]);
        let (mut pfirst, mut plast) = (mid, mid + 1);
        while pfirst > 0 && equal(v, pfirst - 1, pfirst) {
            pfirst -= 1;
        }
        while plast < end && equal(v, plast, pfirst) {
            plast += 1;
        }
        let (mut gfirst, mut glast) = (plast, pfirst);
        loop {
            while gfirst < end {
                if !less(&v[pfirst], &v[gfirst]) {
                    if less(&v[gfirst], &v[pfirst]) {
                        break;
                    }
                    v.swap(plast, gfirst);
                    plast += 1;
                }
                gfirst += 1;
            }
            while glast > 0 {
                if !less(&v[glast - 1], &v[pfirst]) {
                    if less(&v[pfirst], &v[glast - 1]) {
                        break;
                    }
                    pfirst -= 1;
                    v.swap(pfirst, glast - 1);
                }
                glast -= 1;
            }
            if glast == 0 && gfirst == end {
                return (pfirst, plast);
            }
            if glast == 0 {
                if plast != gfirst {
                    v.swap(pfirst, plast);
                }
                plast += 1;
                v.swap(pfirst, gfirst);
                pfirst += 1;
                gfirst += 1;
            } else if gfirst == end {
                glast -= 1;
                pfirst -= 1;
                v.swap(glast, pfirst);
                plast -= 1;
                v.swap(pfirst, plast);
            } else {
                glast -= 1;
                v.swap(gfirst, glast);
                gfirst += 1;
            }
        }
    }

    fn heap_sort<T: Copy>(v: &mut [T], less: Less<T>) {
        for hole in (0..v.len() >> 1).rev() {
            let x = v[hole];
            fill_hole(v, hole, x, less);
        }
        for last in (1..v.len()).rev() {
            let x = v[last];
            v[last] = v[0];
            fill_hole(&mut v[..last], 0, x, less);
        }
    }

    /// Move the hole down to a leaf, then up to where `x` belongs.
    fn fill_hole<T: Copy>(v: &mut [T], mut hole: usize, x: T, less: Less<T>) {
        let (top, bottom) = (hole, v.len());
        let non_leaf = (bottom - 1) >> 1;
        let mut i = hole;
        while i < non_leaf {
            i = 2 * i + 2;
            if less(&v[i], &v[i - 1]) {
                i -= 1;
            }
            v[hole] = v[i];
            hole = i;
        }
        if i == non_leaf && bottom % 2 == 0 {
            v[hole] = v[bottom - 1];
            hole = bottom - 1;
        }
        while top < hole {
            let parent = (hole - 1) >> 1;
            if !less(&v[parent], &x) {
                break;
            }
            v[hole] = v[parent];
            hole = parent;
        }
        v[hole] = x;
    }
}

// Part of the LLVM Project. SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
/// libc++, `__algorithm/sort.h` and the heap functions next to it: a pattern-defeating quicksort, without the bitset
/// partition (that one needs the default comparison).
pub mod libcxx {
    use super::Less;

    pub fn sort<T: Copy>(v: &mut [T], less: Less<T>) {
        if !v.is_empty() {
            introsort(v, 0, v.len(), less, 2 * v.len().ilog2(), true);
        }
    }

    fn sort3<T: Copy>(v: &mut [T], x: usize, y: usize, z: usize, less: Less<T>) {
        if !less(&v[y], &v[x]) {
            if less(&v[z], &v[y]) {
                v.swap(y, z);
                if less(&v[y], &v[x]) {
                    v.swap(x, y);
                }
            }
        } else if less(&v[z], &v[y]) {
            v.swap(x, z);
        } else {
            v.swap(x, y);
            if less(&v[z], &v[y]) {
                v.swap(y, z);
            }
        }
    }

    /// Up to five elements: a network for three, the others inserted one by one.
    fn sort_small<T: Copy>(v: &mut [T], less: Less<T>) {
        if v.len() == 2 && less(&v[1], &v[0]) {
            v.swap(0, 1);
        }
        if v.len() >= 3 {
            sort3(v, 0, 1, 2, less);
        }
        for i in 3..v.len() {
            insert(v, i, less);
        }
    }

    /// Insert `v[i]` into the sorted `v[..i]`. Returns whether it had to move.
    fn insert<T: Copy>(v: &mut [T], i: usize, less: Less<T>) -> bool {
        let x = v[i];
        let mut hole = i;
        while hole > 0 && less(&x, &v[hole - 1]) {
            v[hole] = v[hole - 1];
            hole -= 1;
        }
        v[hole] = x;
        hole != i
    }

    /// Insertion sort that gives up after 8 moves. Returns whether the slice is sorted.
    fn insertion_sort_incomplete<T: Copy>(v: &mut [T], less: Less<T>) -> bool {
        if v.len() <= 5 {
            sort_small(v, less);
            return true;
        }
        sort3(v, 0, 1, 2, less);
        let mut moves = 0;
        for i in 3..v.len() {
            if insert(v, i, less) {
                moves += 1;
                if moves == 8 {
                    return i + 1 == v.len();
                }
            }
        }
        true
    }

    /// Sorts `v[first..last]`; `leftmost` is false if `v[first - 1]` is a bound for the range.
    fn introsort<T: Copy>(
        v: &mut [T],
        mut first: usize,
        mut last: usize,
        less: Less<T>,
        mut depth: u32,
        mut leftmost: bool,
    ) {
        loop {
            let len = last - first;
            if len <= 5 {
                return sort_small(&mut v[first..last], less);
            }
            if len < 24 {
                for i in 1..len {
                    insert(&mut v[first..last], i, less);
                }
                return;
            }
            if depth == 0 {
                return heap_sort(&mut v[first..last], less);
            }
            depth -= 1;
            let half = first + len / 2;
            if len > 128 {
                sort3(v, first, half, last - 1, less);
                sort3(v, first + 1, half - 1, last - 2, less);
                sort3(v, first + 2, half + 1, last - 3, less);
                sort3(v, half - 1, half, half + 1, less);
                v.swap(first, half);
            } else {
                sort3(v, half, first, last - 1, less);
            }
            if !leftmost && !less(&v[first - 1], &v[first]) {
                first += partition_equals_left(&mut v[first..last], less);
                continue;
            }
            let (p, already_partitioned) = partition_equals_right(&mut v[first..last], less);
            let pivot = first + p;
            if already_partitioned {
                let left_sorted = insertion_sort_incomplete(&mut v[first..pivot], less);
                if insertion_sort_incomplete(&mut v[pivot + 1..last], less) {
                    if left_sorted {
                        return;
                    }
                    last = pivot;
                    continue;
                } else if left_sorted {
                    first = pivot + 1;
                    continue;
                }
            }
            introsort(v, first, pivot, less, depth, leftmost);
            leftmost = false;
            first = pivot + 1;
        }
    }

    /// The pivot is `v[0]`. Returns its final position, and whether nothing had to be swapped.
    fn partition_equals_right<T: Copy>(v: &mut [T], less: Less<T>) -> (usize, bool) {
        let pivot = v[0];
        let (mut first, mut last) = (1, v.len());
        while less(&v[first], &pivot) {
            first += 1;
        }
        loop {
            // without a smaller element on the left, nothing else stops this search
            if first == 1 && first >= last {
                break;
            }
            last -= 1;
            if less(&v[last], &pivot) {
                break;
            }
        }
        let already_partitioned = first >= last;
        while first < last {
            v.swap(first, last);
            first += 1;
            while less(&v[first], &pivot) {
                first += 1;
            }
            last -= 1;
            while !less(&v[last], &pivot) {
                last -= 1;
            }
        }
        v[0] = v[first - 1];
        v[first - 1] = pivot;
        (first - 1, already_partitioned)
    }

    /// The pivot is `v[0]`. Returns the start of the elements above it.
    fn partition_equals_left<T: Copy>(v: &mut [T], less: Less<T>) -> usize {
        let pivot = v[0];
        let (mut first, mut last) = (1, v.len());
        while first < last && !less(&pivot, &v[first]) {
            first += 1;
        }
        if first < last {
            last -= 1;
            while less(&pivot, &v[last]) {
                last -= 1;
            }
        }
        while first < last {
            v.swap(first, last);
            first += 1;
            while !less(&pivot, &v[first]) {
                first += 1;
            }
            last -= 1;
            while less(&pivot, &v[last]) {
                last -= 1;
            }
        }
        v[0] = v[first - 1];
        v[first - 1] = pivot;
        first
    }

    fn heap_sort<T: Copy>(v: &mut [T], less: Less<T>) {
        let n = v.len();
        // an odd length: every parent has two children
        let odd = if n & 1 == 1 { n } else { n - 1 };
        for start in (0..=(odd - 2) / 2).rev() {
            sift_down(&mut v[..odd], start, less);
        }
        sift_up(v, less);
        for n in (2..=n).rev() {
            let top = v[0];
            let hole = floyd_sift_down(&mut v[..n], less);
            if hole == n - 1 {
                v[hole] = top;
            } else {
                v[hole] = v[n - 1];
                v[n - 1] = top;
                sift_up(&mut v[..=hole], less);
            }
        }
    }

    fn sift_down<T: Copy>(v: &mut [T], mut start: usize, less: Less<T>) {
        let last_parent = (v.len() - 2) / 2;
        let larger_child = |v: &[T], i: usize| 2 * i + 1 + less(&v[2 * i + 1], &v[2 * i + 2]) as usize;
        let mut child = larger_child(v, start);
        if less(&v[child], &v[start]) {
            return;
        }
        let top = v[start];
        loop {
            v[start] = v[child];
            start = child;
            if last_parent < child {
                break;
            }
            child = larger_child(v, child);
            if less(&v[child], &top) {
                break;
            }
        }
        v[start] = top;
    }

    /// Move the hole at the top down to a leaf.
    fn floyd_sift_down<T: Copy>(v: &mut [T], less: Less<T>) -> usize {
        let mut hole = 0;
        loop {
            let mut child = 2 * hole + 1;
            if child + 1 < v.len() && less(&v[child], &v[child + 1]) {
                child += 1;
            }
            v[hole] = v[child];
            hole = child;
            if child > (v.len() - 2) / 2 {
                return hole;
            }
        }
    }

    /// Move the last element up to where it belongs.
    fn sift_up<T: Copy>(v: &mut [T], less: Less<T>) {
        let mut hole = v.len() - 1;
        let x = v[hole];
        while hole > 0 {
            let parent = (hole - 1) / 2;
            if !less(&v[parent], &x) {
                break;
            }
            v[hole] = v[parent];
            hole = parent;
        }
        v[hole] = x;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const GAS: u32 = u32::MAX;
    thread_local!(static KILLER: RefCell<(Vec<u32>, u32, u32)> = const { RefCell::new((Vec::new(), 0, 0)) });

    /// McIlroy's "killer adversary": decides the values while sorting, so that every pivot is a bad one.
    fn adversary(x: &u32, y: &u32) -> bool {
        KILLER.with(|k| {
            let (values, next, candidate) = &mut *k.borrow_mut();
            let (i, j) = (*x as usize, *y as usize);
            if values[i] == GAS && values[j] == GAS {
                values[if *x == *candidate { i } else { j }] = *next;
                *next += 1;
            }
            if values[i] == GAS {
                *candidate = *x;
            } else if values[j] == GAS {
                *candidate = *y;
            }
            values[i] < values[j]
        })
    }

    #[test]
    fn sorts_everything() {
        let less: Less<u32> = |a, b| a < b;
        let mut seed = 0x2545_f491u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        for sort in [msvc::sort, libcxx::sort] as [fn(&mut [u32], Less<u32>); 2] {
            for n in (0..70).chain([100, 127, 128, 129, 130, 200, 500, 1000, 3000]) {
                // what the adversary settled on drives the next sort into its heap sort
                KILLER.with(|k| *k.borrow_mut() = (vec![GAS; n as usize], 0, 0));
                sort(&mut (0..n).collect::<Vec<_>>(), adversary);
                let killer = KILLER.with(|k| k.borrow().0.clone());
                let inputs: [Vec<u32>; 7] = [
                    killer,
                    (0..n).collect(),
                    (0..n).rev().collect(),
                    vec![7; n as usize],
                    (0..n).map(|_| next()).collect(),
                    (0..n).map(|_| next() % 4).collect(),
                    (0..n).map(|i| if i % 9 == 0 { next() } else { i }).collect(),
                ];
                for input in inputs {
                    let (mut got, mut want) = (input.clone(), input);
                    sort(&mut got, less);
                    want.sort();
                    assert_eq!(got, want);
                }
            }
        }
    }
}
