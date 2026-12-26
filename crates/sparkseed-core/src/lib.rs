//! Core pure-Rust engine for Sparkseed.
//!
//! Phase 0 establishes the workspace boundary and baseline invariants.

/// Returns the crate baseline version synchronized with `package.json`.
pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_version_matches_baseline() {
        assert_eq!(core_version(), "0.7.4");
    }
}
