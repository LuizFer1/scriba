use super::folds::{fold_range, is_foldable};
use super::units;

fn fold(source: &str, ix: usize) -> Option<std::ops::Range<usize>> {
    fold_range(source, &units(source), ix)
}

#[test]
fn h2_folds_until_next_h2_or_h1_but_not_h3() {
    let source = "## a\nx\n### b\ny\n## c\nz\n";
    assert_eq!(fold(source, 0), Some(1..4));
    let source = "## a\nx\n# b\n";
    assert_eq!(fold(source, 0), Some(1..2));
}

#[test]
fn heading_at_end_runs_to_the_last_unit() {
    let source = "# a\nx\ny\n";
    let count = units(source).len();
    assert_eq!(fold(source, 0), Some(1..count));
}

#[test]
fn heading_without_content_is_not_foldable() {
    assert_eq!(fold("# a\n", 0), None);
    assert_eq!(fold("## a\n# b\nx\n", 0), None);
    assert!(!is_foldable("# a\n", &units("# a\n"), 0));
}

#[test]
fn frontmatter_and_code_are_not_foldable() {
    let source = "---\ntitle: a\n---\n\n```\ncode\n```\n";
    let all = units(source);
    assert!((0..all.len()).all(|ix| !is_foldable(source, &all, ix)));
}

#[test]
fn hash_inside_code_is_not_a_heading() {
    let source = "# a\n```\n# not\n```\nx\n";
    let all = units(source);
    assert_eq!(fold_range(source, &all, 0), Some(1..all.len()));
}

#[test]
fn callout_hides_only_its_own_body() {
    let source = "> [!note]- t\n> a\n> b\n\nafter\n";
    assert_eq!(fold(source, 0), Some(1..2));
}

#[test]
fn nested_callout_folds_inside_the_outer_one() {
    let source = "> [!note]\n> a\n> > [!bug]\n> > c\n> d\n\nx\n";
    assert_eq!(fold(source, 0), Some(1..4));
    assert_eq!(fold(source, 2), Some(3..4));
}

#[test]
fn list_item_hides_children_but_not_its_sibling() {
    let source = "- um\n  - filha\n    - neta\n- irma\n";
    assert_eq!(fold(source, 0), Some(1..3));
    assert_eq!(fold(source, 1), Some(2..3));
}

#[test]
fn list_item_without_children_is_not_foldable() {
    assert_eq!(fold("- um\n- dois\n", 0), None);
    assert_eq!(fold("- um\n\nfora\n", 0), None);
}

#[test]
fn task_with_subtasks_folds() {
    assert_eq!(
        fold("- [ ] a\n  - [x] b\n  - [ ] c\n- [ ] d\n", 0),
        Some(1..3)
    );
}

#[test]
fn list_inside_a_quote_folds() {
    let source = "> - um\n>   - filha\n> - dois\n";
    assert_eq!(fold(source, 0), Some(1..2));
}

#[test]
fn blank_line_between_children_is_hidden_but_trailing_one_is_not() {
    let source = "- um\n  - a\n\n  - b\n\nfora\n";
    assert_eq!(fold(source, 0), Some(1..4));
}

#[test]
fn empty_sibling_item_ends_the_children() {
    let source = "- um\n  - a\n-\n  - b\n";
    let units = units(source);
    let range = fold_range(source, &units, 0).expect("dobra");
    assert_eq!(range, 1..2);
}
