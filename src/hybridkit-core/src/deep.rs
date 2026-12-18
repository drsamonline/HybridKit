//! Deep-removal tiers and refusal rules.

use super::plan::DeepTier;

/// Deep removal tiers T0 through T5.
///
/// T5 is always refused.
/// -ResetBase is refused after T3.
pub fn tier_allowed(tier: DeepTier) -> bool {
    matches!(tier, DeepTier::T0 | DeepTier::T1 | DeepTier::T2 | DeepTier::T3 | DeepTier::T4)
}

pub fn reset_base_allowed(after_tier: DeepTier) -> bool {
    after_tier <= DeepTier::T3
}

// Replacement strategies are checked in `config::check_replacements`, next to
// the data they validate.
