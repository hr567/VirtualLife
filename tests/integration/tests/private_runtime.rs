use virtual_life_2d::{font, pixels};
// Resolve each private suite in the original module's scope, with stable source paths.
macro_rules! regression {
    ($suite:literal) => {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../regression/runtime/",
            $suite,
            "/mod.rs"
        ));
    };
}
pub(crate) use regression;
include!("../../../framework/runtime/src/lib.rs");
