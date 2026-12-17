//! Field access into a decoded value tree by schema field name, with the generated accessors' semantics: an
//! absent scalar reads as its schema default (`GetField<T>(VT_X, default)`), an absent vector or struct reads as null
//! (`GetPointer` / `GetStruct`). Field ids are shuffled per build,
//! so every lookup goes through the document's own layout schema; struct members are read at the byte offsets that
//! schema records, never at hard-coded positions.
