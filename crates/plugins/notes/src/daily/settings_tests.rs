use super::tokens_in;

#[test]
fn a_code_that_comes_back_is_listed_once() {
    assert_eq!(tokens_in("DD-MM/DD"), ["DD", "MM"]);
    assert_eq!(tokens_in("YYYY/YYYY-MM"), ["YYYY", "MM"]);
    assert_eq!(tokens_in("YY-YYYY"), ["YY", "YYYY"]);
    assert!(tokens_in("nota").is_empty());
}
