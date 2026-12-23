use rhenium_problem::testcase::natural_cmp;
use std::cmp::Ordering;

#[test]
fn sorts_numbered_stems_by_magnitude_then_padding() {
    for (mut stems, expected) in [
        (["100", "2", "10", "1"], ["1", "2", "10", "100"]),
        (
            ["case_10", "case_02", "case_2", "case_100"],
            ["case_2", "case_02", "case_10", "case_100"],
        ),
        (
            ["data2", "data01", "data001", "data1"],
            ["data1", "data01", "data001", "data2"],
        ),
        (["01", "00", "1", "0"], ["0", "00", "1", "01"]),
    ] {
        stems.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(stems, expected);
    }
}

#[test]
fn compares_digit_runs_beyond_u128_without_overflow() {
    let above_max = "340282366920938463463374607431768211456";
    let larger = "340282366920938463463374607431768211457";
    assert_eq!(natural_cmp(above_max, larger), Ordering::Less);
    assert_eq!(
        natural_cmp(&"9".repeat(200), &format!("1{}", "0".repeat(200))),
        Ordering::Less
    );
    assert_eq!(
        natural_cmp(above_max, &format!("00{above_max}")),
        Ordering::Less
    );
}

#[test]
fn comparison_is_a_strict_total_order() {
    let ordered = [
        "", "-", "0", "00", "1", "1a2", "1a10", "01", "2", "100", "a", "a1", "a1b", "a01", "a2",
        "aa", "é", "一2", "一10", "１",
    ];
    for (i, a) in ordered.iter().enumerate() {
        for (j, b) in ordered.iter().enumerate() {
            let ab = natural_cmp(a, b);
            assert_eq!(ab, i.cmp(&j), "{a:?} vs {b:?}");
            assert_eq!(ab, natural_cmp(b, a).reverse());
            for c in &ordered[j + 1..] {
                if ab.is_lt() {
                    assert!(natural_cmp(a, c).is_lt(), "{a:?} < {b:?} < {c:?}");
                }
            }
        }
    }
}
