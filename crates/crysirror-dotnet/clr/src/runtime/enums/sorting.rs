//! The fixed Array.Sort(keys,names) introsort, including duplicate ordering.
use super::Entry;

fn swap_greater(a: &mut [Entry], x: usize, y: usize) {
    if a[x].bits > a[y].bits {
        a.swap(x, y);
    }
}

pub(super) fn sort(mut a: &mut [Entry], mut depth: usize) {
    while a.len() > 1 {
        let n = a.len();
        if n <= 16 {
            if n == 2 {
                swap_greater(a, 0, 1);
                return;
            }
            if n == 3 {
                swap_greater(a, 0, 1);
                swap_greater(a, 0, 2);
                swap_greater(a, 1, 2);
                return;
            }
            for i in 1..n {
                let mut j = i;
                while j > 0 && a[j].bits < a[j - 1].bits {
                    a.swap(j, j - 1);
                    j -= 1;
                }
            }
            return;
        }
        if depth == 0 {
            heapsort(a);
            return;
        }
        depth -= 1;
        let high = n - 1;
        let mid = high / 2;
        swap_greater(a, 0, mid);
        swap_greater(a, 0, high);
        swap_greater(a, mid, high);
        let pivot = a[mid].bits;
        a.swap(mid, high - 1);
        let (mut left, mut right) = (0, high - 1);
        loop {
            left += 1;
            while a[left].bits < pivot {
                left += 1;
            }
            right -= 1;
            while a[right].bits > pivot {
                right -= 1;
            }
            if left >= right {
                break;
            }
            a.swap(left, right);
        }
        if left != high - 1 {
            a.swap(left, high - 1);
        }
        sort(&mut a[left + 1..], depth);
        a = &mut a[..left];
    }
}

fn down(a: &mut [Entry], mut i: usize, n: usize) {
    while i <= n / 2 {
        let mut child = i * 2;
        if child < n && a[child - 1].bits < a[child].bits {
            child += 1;
        }
        if a[i - 1].bits >= a[child - 1].bits {
            break;
        }
        a.swap(i - 1, child - 1);
        i = child;
    }
}

fn heapsort(a: &mut [Entry]) {
    let n = a.len();
    for i in (1..=n / 2).rev() {
        down(a, i, n);
    }
    for i in (2..=n).rev() {
        a.swap(0, i - 1);
        down(a, 1, i - 1);
    }
}
