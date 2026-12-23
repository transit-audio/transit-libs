#![forbid(unsafe_code)]
macro_rules! variant {
    ($module:ident, $lib:ident) => {
        mod $module {
            use $lib as aiff;
            include!("aiff-body.inc");
        }
    };
}
variant!(old, baseline);
variant!(duplicate, control);
variant!(new, candidate);
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("baseline") => old::main(),
        Some("control") => duplicate::main(),
        Some("candidate") => new::main(),
        _ => panic!("expected variant name"),
    }
}
