//! A document's look at its client's change list that failed, in words.
//!
//! A model, picture or clip document looks at the change list before it says whether its steps are in it and before
//! anything of it goes there. When the list cannot be read (the file a change put there is gone or cannot be opened,
//! say), the document keeps the reason and shows it: what it says of the list is then what it knew before, not what
//! is there now. It is as it was, with every step; nothing of it goes into the list until a look worked again.

/// What a document says while its last look at the change list failed with `why`.
pub(crate) fn unchecked(title: &str, why: &str) -> String {
    format!(
        "The change list could not be checked for {title}: {}. The document is as it was, with every step. Whether \
         its steps are in the change list is what it knew before, not what is there now, and nothing of it goes into \
         the list until it was read: Look again tries.",
        why.trim_end_matches('.')
    )
}

/// What a stage says when the look before it failed with `why`: nothing was added.
pub(crate) fn not_staged(title: &str, why: &str) -> String {
    format!(
        "{title} was not added to the change list: the list could not be checked ({}), so nobody knows which file \
         it holds here now. The document and its steps are as they were. Look again when the list can be read.",
        why.trim_end_matches('.')
    )
}
