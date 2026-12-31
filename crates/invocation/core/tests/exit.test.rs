use crate::types::exit::Exit;

#[test]
fn each_outcome_keeps_the_number_its_callers_read() {
    let numbers = [Exit::Passed, Exit::Broken, Exit::Refused, Exit::Failed].map(Exit::number);
    assert_eq!(numbers, [0, 1, 2, 3]);
}
