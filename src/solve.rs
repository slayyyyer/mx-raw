//! Equations of motion, solved: a symmetric system with one row for each way the bike can move.

/// Six ways for the frame, then bars, fork, swingarm, both wheels, the rider up and back, and the crank.
pub const N: usize = 14;
pub type Row = [f64; N];
pub type Square = [Row; N];

pub fn dot(a: &Row, b: &Row) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Readies `a`, of which only the lower half counts, for `solve`.
pub fn split(a: &mut Square) {
    for j in 0..N {
        let mut scaled = [0.0; N]; // row j times the diagonal so far
        for k in 0..j {
            scaled[k] = a[j][k] * a[k][k];
            a[j][j] -= a[j][k] * scaled[k];
        }
        let d = a[j][j];
        for i in j + 1..N {
            let mut v = a[i][j];
            for k in 0..j {
                v -= a[i][k] * scaled[k];
            }
            a[i][j] = v / d;
        }
    }
}

/// Turns `b` into the x of a x = b, for an `a` that was split.
pub fn solve(a: &Square, b: &mut Row) {
    for i in 0..N {
        for k in 0..i {
            b[i] -= a[i][k] * b[k];
        }
    }
    for i in (0..N).rev() {
        b[i] /= a[i][i];
        for k in i + 1..N {
            b[i] -= a[k][i] * b[k];
        }
    }
}

#[cfg(test)]
#[path = "tests/solve.rs"]
mod tests;
