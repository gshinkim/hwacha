//! The app's one feature [`Registry`]. A feature crate adds its dependency to `app/Cargo.toml`
//! and one `handlers()` line below.
use hwacha_engine::Registry;

pub fn build() -> Registry {
    Registry::new(vec![
        hwacha_engine::handlers(),
        hwacha_export::handlers(),
        #[cfg(feature = "assistant")]
        hwacha_ai::handlers(),
        hwacha_bifurcation::handlers(),
        hwacha_calibration::handlers(),
        hwacha_pathway::handlers(),
        hwacha_validation::handlers(),
        // hwacha_calibration::handlers(),  <- one line per feature crate
    ])
}
