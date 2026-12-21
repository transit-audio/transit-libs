#[path = "../examples/sequence.rs"]
mod sequence;

#[test]
fn overlapping_tables_and_retry() {
    sequence::main();
}
