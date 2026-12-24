use super::*;

#[test]
fn equations_are_solved() {
    // any B Bt + 1 is symmetric and positive
    let mut seed = 7u64;
    let mut next = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 40) as f64 / (1u64 << 24) as f64 - 0.5 };
    for _ in 0..50 {
        let b: Square = std::array::from_fn(|_| std::array::from_fn(|_| next() * 10.0));
        let a: Square = std::array::from_fn(|i| std::array::from_fn(|j| dot(&b[i], &b[j]) + (i == j) as u8 as f64));
        let mut parts = a;
        split(&mut parts);
        for _ in 0..2 {
            let x: Row = std::array::from_fn(|_| next());
            let mut y: Row = std::array::from_fn(|i| dot(&a[i], &x));
            solve(&parts, &mut y);
            assert!(x.iter().zip(&y).all(|(a, b)| (a - b).abs() < 1e-7), "{x:?} {y:?}");
        }
    }
}
