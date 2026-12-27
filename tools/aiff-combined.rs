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
variant!(short, just16);
variant!(wide, just32);
variant!(both, together);
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("baseline") => old::main(),
        Some("control") => duplicate::main(),
        Some("just16") => short::main(),
        Some("just32") => wide::main(),
        Some("together") => both::main(),
        _ => panic!("expected variant name"),
    }
}
