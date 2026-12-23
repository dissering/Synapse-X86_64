//! Luau numeric semantics shared by the compiler's constant folder and the VM.

/// Luau floor division (`a // b`).
pub fn floor_div(a: f64, b: f64) -> f64 {
    (a / b).floor()
}

/// Luau modulo: the result takes the sign of the divisor.
pub fn luau_mod(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        return f64::NAN;
    }
    let mut r = a % b;
    if (r > 0.0 && b < 0.0) || (r < 0.0 && b > 0.0) {
        r += b;
    }
    r
}
