use jiff::civil::date;

use super::eval::BaseValue::{self, Bool, Null, Number, Text};
use super::summary::{SummaryKind, SummaryValue, summarize};
use crate::time::events::When;

fn n(x: f64) -> SummaryValue {
    SummaryValue::Number(x)
}

fn day(y: i16, m: i8, d: i8) -> BaseValue {
    BaseValue::Date(When::Date(date(y, m, d)))
}

#[test]
fn empty_values_are_ignored() {
    let v = [Number(2.0), Null, Text(String::new()), Number(4.0)];
    assert_eq!(summarize(SummaryKind::Sum, &v), n(6.0));
    assert_eq!(summarize(SummaryKind::Average, &v), n(3.0));
    assert_eq!(summarize(SummaryKind::Count, &v), n(4.0));
    assert_eq!(summarize(SummaryKind::Filled, &v), n(2.0));
    assert_eq!(summarize(SummaryKind::Empty, &v), n(2.0));
}

#[test]
fn mixed_types_sum_only_numbers() {
    let v = [Number(1.5), Text("x".into()), Bool(true), Number(2.5)];
    assert_eq!(summarize(SummaryKind::Sum, &v), n(4.0));
    assert_eq!(summarize(SummaryKind::Average, &v), n(2.0));
    assert_eq!(summarize(SummaryKind::Max, &v), n(2.5));
    assert_eq!(summarize(SummaryKind::Min, &v), n(1.5));
}

#[test]
fn only_empty_values_sum_zero_and_have_no_average() {
    let v = [Null, Null];
    assert_eq!(summarize(SummaryKind::Sum, &v), n(0.0));
    assert_eq!(summarize(SummaryKind::Average, &v), SummaryValue::Absent);
    assert_eq!(summarize(SummaryKind::Min, &v), SummaryValue::Absent);
    assert_eq!(summarize(SummaryKind::Max, &[]), SummaryValue::Absent);
}

#[test]
fn min_and_max_work_on_dates() {
    let v = [
        day(2026, 3, 1),
        Null,
        Text("2025-12-31".into()),
        day(2026, 1, 5),
    ];
    let at = |y, m, d| SummaryValue::Date(date(y, m, d).at(0, 0, 0, 0));
    assert_eq!(summarize(SummaryKind::Min, &v), at(2025, 12, 31));
    assert_eq!(summarize(SummaryKind::Max, &v), at(2026, 3, 1));
}

#[test]
fn unique_counts_distinct_filled_values() {
    let v = [Number(1.0), Number(1.0), Text("a".into()), Null];
    assert_eq!(summarize(SummaryKind::Unique, &v), n(2.0));
}

#[test]
fn names_follow_obsidian_and_unknown_is_unsupported() {
    for (name, kind) in [
        ("Sum", SummaryKind::Sum),
        ("Average", SummaryKind::Average),
        ("Min", SummaryKind::Min),
        ("Max", SummaryKind::Max),
        ("Filled", SummaryKind::Filled),
        ("Empty", SummaryKind::Empty),
        ("Unique", SummaryKind::Unique),
    ] {
        assert_eq!(SummaryKind::parse(name), kind);
    }
    let unknown = SummaryKind::parse("values.mean()");
    assert_eq!(unknown, SummaryKind::Unsupported);
    assert_eq!(
        summarize(unknown, &[Number(1.0)]),
        SummaryValue::Unsupported
    );
}
