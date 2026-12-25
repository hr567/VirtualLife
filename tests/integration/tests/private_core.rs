// Resolve each private suite in the original module's scope, with stable source paths.
macro_rules! regression {
    ($suite:literal) => {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../regression/core/",
            $suite,
            "/mod.rs"
        ));
    };
}
pub(crate) use regression;
include!("../../../framework/core/src/lib.rs");
