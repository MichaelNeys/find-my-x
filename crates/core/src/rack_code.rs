//! The rule for rack codes: no whitespace, and ASCII case does not matter.
//!
//! A visitor types the code of the rack they stand at in any case and with
//! any whitespace (`docs/routing.md`, "Start and destination"). A stored code
//! never contains whitespace and is unique per level regardless of case
//! (`docs/data-model.md`, "Constraints in the schema"), so a typed code finds
//! at most one rack. Whitespace means ASCII whitespace and case means ASCII
//! case only, like SQLite `COLLATE NOCASE` and the `CHECK` on `rack.code`, so
//! the database, the snapshot and the router agree.

/// Returns whether a character is whitespace in the sense of the rack-code
/// rule.
///
/// The set is space, tab, line feed, vertical tab, form feed and carriage
/// return: the characters the schema's `CHECK` keeps out of `rack.code`.
/// [`char::is_ascii_whitespace`] leaves out the vertical tab, so it is not
/// used.
///
/// # Arguments
///
/// * `c` - The character.
///
/// # Returns
///
/// `true` when `c` is one of those six characters.
pub fn is_code_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// Returns whether a typed code finds a stored rack code.
///
/// Every whitespace character (see [`is_code_whitespace`]) is removed from
/// `typed`, around it and in between, and the rest is compared with `stored`
/// ignoring ASCII case: only `a`-`z` and `A`-`Z` fold. So `" k 01 "` matches
/// `K01`, but `É01` does not match `é01`.
///
/// # Arguments
///
/// * `stored` - The code of a rack, as the snapshot holds it.
/// * `typed` - The code a visitor typed, as typed.
///
/// # Returns
///
/// `true` when `typed` without whitespace equals `stored` up to ASCII case.
pub fn codes_match(stored: &str, typed: &str) -> bool {
    let typed: String = typed.chars().filter(|&c| !is_code_whitespace(c)).collect();
    stored.eq_ignore_ascii_case(&typed)
}

/// Returns the form of a stored code under which codes that differ only in
/// ASCII case are equal.
///
/// Two racks on one level may not have the same folded code, like the
/// unique index on `rack (level_id, code COLLATE NOCASE)`.
///
/// # Arguments
///
/// * `code` - The code of a rack.
///
/// # Returns
///
/// `code` with `A`-`Z` turned into `a`-`z`; every other character is kept.
pub fn folded_code(code: &str) -> String {
    code.to_ascii_lowercase()
}
