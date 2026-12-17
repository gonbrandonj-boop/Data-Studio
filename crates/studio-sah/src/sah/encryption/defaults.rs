//! The serde defaults and skip tests the recipe types share.

use studio_crypt::block::{BlockSpec, CipherId};

#[allow(clippy::trivially_copy_pass_by_ref)]
pub(crate) const fn is_false(b: &bool) -> bool {
    !*b
}

pub(crate) fn is_default<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

/// AES, the cipher a recipe names when it names none.
pub(crate) fn aes() -> BlockSpec {
    BlockSpec::new(CipherId::Aes)
}

pub(crate) fn is_aes(b: &BlockSpec) -> bool {
    *b == aes()
}
