// SPDX-License-Identifier: Apache-2.0

#[test]
#[should_panic]
fn a_sum_that_is_too_large_stops_the_program() {
    let left = std::hint::black_box(u64::MAX);
    let right = std::hint::black_box(1_u64);
    let _ = std::hint::black_box(left + right);
}
