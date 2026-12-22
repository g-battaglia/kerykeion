//! `difflib` close-match hints.
//!
//! This module ports the hint suffixes the pinned `kerykeion-cli` 6.0.3
//! appends to four otherwise pure validation errors via the CPython
//! standard library [`difflib.get_close_matches`](https://docs.python.org/3/library/difflib.html)
//! (tested against CPython 3.14; the algorithm is the long-stable
//! Ratcliff–Obershelp gestalt matcher, so the port does not track a moving
//! target):
//!
//! - `subject_resolver.resolve_sidereal_mode`: `Did you mean: a, b?`
//!   over the `SiderealMode` members (`n=3`, `cutoff=0.5`)
//!   ([`sidereal_hint`], wired into
//!   [`crate::call::cli_validation::resolve_sidereal_mode`]);
//! - `commands/info.py` `literals`: `(did you mean 'x'?)` over the literal
//!   table names (`n=1`, default `cutoff=0.6`)
//!   ([`info_literal_hint`], wired into
//!   [`crate::call::cli_info::resolve_literal_name`]);
//! - `introspect._coerce_literal`: `(did you mean 'x'?)` over the
//!   stringified `Literal` choices (`n=1`, default `cutoff=0.6`)
//!   ([`literal_choice_hint`] and [`literal_choice_error`] for string choices);
//! - `profiles.resolve_path`: `Did you mean: a, b?` over the stored
//!   profile names (`n=5`, `cutoff=0.4`)
//!   ([`profile_suggestions`] and [`profile_not_found_message`]).
//!
//! Python compatibility: [`close_matches`] reproduces
//! `difflib.get_close_matches` exactly for the pinned call shapes — the
//! `real_quick_ratio` / `quick_ratio` pre-filters, the gestalt `ratio`
//! over longest junk-free matching blocks, and the best-`n` selection
//! ordered by decreasing score with ties broken towards the larger string
//! (the `heapq.nlargest` tuple order on `(score, candidate)`; candidate
//! order never decides because the pinned candidate sets hold unique
//! entries). The port fixes `isjunk=None` (like every pinned call site,
//! which passes no junk predicate) and keeps the `autojunk` popular-element
//! purge for sequences of 200 or more characters (no pinned candidate or
//! word reaches that length; the arm is ported so longer profile names
//! behave identically).
//!
//! Symbols, formulas and units: the similarity `ratio` is the dimensionless
//! gestalt score `2*M/T` in `[0, 1]`, where `M` is the number of matching
//! characters and `T` the combined length (`_calculate_ratio`; the empty /
//! empty pair scores `1.0`). Lengths count Unicode scalar values (`char`),
//! like Python counts string elements; tie-break comparison follows Unicode
//! code-point order on both sides (Rust byte-wise `str` order coincides
//! with code-point order for UTF-8). Lone surrogates — the only inputs the
//! two counters could disagree on — are unrepresentable in a Rust `&str`,
//! so every reachable input counts identically on both sides.
//!
//! Domain and preconditions: `n >= 1` and `cutoff` in `[0.0, 1.0]` — the
//! pin raises `ValueError` otherwise, and every pinned call site passes a
//! valid pair (`1`/`3`/`5` with `0.6`/`0.5`/`0.4`), so the port documents
//! the precondition instead of adding a new error variant.
//!
//! Reference: `validation/references/reference-cli-hints/cases.json`, dumped by
//! `tools/reference/dump_cli_hints_reference.py` from the real stdlib `difflib` and
//! the real pinned helpers (`git show <pin>`, no backend import).
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli_hints::{close_matches, info_literal_hint, sidereal_hint};
//!
//! let modes = ["LAHIRI", "FAGAN_BRADLEY", "RAMAN"];
//! assert_eq!(sidereal_hint("LAHIR", &modes), " Did you mean: LAHIRI?");
//! assert_eq!(sidereal_hint("ZZZ", &modes), "");
//!
//! let tables = ["SiderealMode", "HousesSystemIdentifier"];
//! assert_eq!(
//!     info_literal_hint("Sidereal", &tables),
//!     " (did you mean 'SiderealMode'?)"
//! );
//! assert!(close_matches("zzz", &tables, 1, 0.6).is_empty());
//! ```

use std::collections::HashMap;

use crate::call::cli_validation::py_repr;

/// The dimensionless gestalt similarity for `matches` matched elements over
/// a combined length of `length` (`difflib._calculate_ratio`).
///
/// `2.0 * matches / length` in the source operator order, with the
/// empty / empty pair scoring `1.0` like the pin.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_hints::calculate_ratio;
///
/// assert_eq!(calculate_ratio(3, 8), 0.75);
/// assert_eq!(calculate_ratio(0, 0), 1.0);
/// ```
pub fn calculate_ratio(matches: usize, length: usize) -> f64 {
    if length == 0 {
        1.0
    } else {
        2.0 * matches as f64 / length as f64
    }
}

/// A two-string gestalt matcher (`difflib.SequenceMatcher` with
/// `isjunk=None`, like every pinned call site).
///
/// The constructor chains the second sequence (`b`, the pinned *word*):
/// for each character, the ascending index list where it occurs, minus the
/// `autojunk` popular-character purge for sequences of 200 or more
/// characters. Matching then runs longest junk-free blocks recursively,
/// exactly like the pin; with `isjunk=None` the junk-extension arms are
/// no-ops and are documented rather than branched on.
struct SequenceMatcher {
    /// First sequence (the pinned candidate `x`).
    a: Vec<char>,
    /// Second sequence (the pinned `word`).
    b: Vec<char>,
    /// For each character of `b`, its ascending indices in `b`.
    b2j: HashMap<char, Vec<usize>>,
}

impl SequenceMatcher {
    /// Chain `b` and hold `a` for comparison.
    fn new(a: &str, b: &str) -> Self {
        let a_chars: Vec<char> = a.chars().collect();
        let b_chars: Vec<char> = b.chars().collect();
        let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
        for (index, element) in b_chars.iter().enumerate() {
            b2j.entry(*element).or_default().push(index);
        }
        // The `autojunk` popular-element purge (`difflib.__chain_b`):
        // characters covering more than 1% of a 200+-character `b` are
        // treated as junk. No pinned word reaches that length; the arm is
        // ported so longer profile names behave identically.
        if b_chars.len() >= 200 {
            let threshold = b_chars.len() / 100 + 1;
            let popular: Vec<char> = b2j
                .iter()
                .filter_map(|(element, indices)| {
                    if indices.len() > threshold {
                        Some(*element)
                    } else {
                        None
                    }
                })
                .collect();
            for element in popular {
                b2j.remove(&element);
            }
        }
        Self {
            a: a_chars,
            b: b_chars,
            b2j,
        }
    }

    /// Longest junk-free matching block in `a[alo..ahi]` / `b[blo..bhi]`.
    ///
    /// Of all maximal blocks, the one starting earliest in `a` wins, then
    /// the one starting earliest in `b` (`difflib.find_longest_match`
    /// with `isjunk=None`, so the junk-extension loops are no-ops).
    fn find_longest_match(
        &self,
        alo: usize,
        ahi: usize,
        blo: usize,
        bhi: usize,
    ) -> (usize, usize, usize) {
        let (mut best_i, mut best_j, mut best_size) = (alo, blo, 0);
        // `j2len[j]` is the longest junk-free match ending with the
        // previous `a` character and `b[j]`; it is rebuilt per row.
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut new_j2len: HashMap<usize, usize> = HashMap::new();
            if let Some(js) = self.b2j.get(&self.a[i]) {
                // Ascending `b` indices: `j >= bhi` ends the row.
                for &j in js {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    // `j == 0` reads a missing `j - 1` entry (0), like
                    // the pin's `j2len.get(j - 1, 0)` with `j - 1 == -1`.
                    let previous = j
                        .checked_sub(1)
                        .and_then(|index| j2len.get(&index).copied())
                        .unwrap_or(0);
                    let k = previous + 1;
                    new_j2len.insert(j, k);
                    if k > best_size {
                        best_i = i + 1 - k;
                        best_j = j + 1 - k;
                        best_size = k;
                    }
                }
            }
            j2len = new_j2len;
        }
        // Extend the best block over matching non-junk characters on both
        // sides (every character is non-junk with `isjunk=None`).
        while best_i > alo && best_j > blo && self.a[best_i - 1] == self.b[best_j - 1] {
            best_i -= 1;
            best_j -= 1;
            best_size += 1;
        }
        while best_i + best_size < ahi
            && best_j + best_size < bhi
            && self.a[best_i + best_size] == self.b[best_j + best_size]
        {
            best_size += 1;
        }
        (best_i, best_j, best_size)
    }

    /// Matching blocks as `(i, j, size)` triples plus the `(len(a),
    /// len(b), 0)` sentinel (`difflib.get_matching_blocks`).
    ///
    /// Adjacent equal blocks collapse, like the pin; the sentinel is the
    /// only zero-size triple. Unlike the pin, blocks are recomputed on
    /// every call (the pin memoizes them per sequence pair): identical
    /// results, no cross-call state.
    fn matching_blocks(&self) -> Vec<(usize, usize, usize)> {
        let (len_a, len_b) = (self.a.len(), self.b.len());
        // The pin keeps a stack (`queue.pop()` takes the last entry).
        let mut queue = vec![(0, len_a, 0, len_b)];
        let mut blocks: Vec<(usize, usize, usize)> = Vec::new();
        while let Some((alo, ahi, blo, bhi)) = queue.pop() {
            let (i, j, k) = self.find_longest_match(alo, ahi, blo, bhi);
            if k > 0 {
                blocks.push((i, j, k));
                if alo < i && blo < j {
                    queue.push((alo, i, blo, j));
                }
                if i + k < ahi && j + k < bhi {
                    queue.push((i + k, ahi, j + k, bhi));
                }
            }
        }
        blocks.sort();
        // Collapse adjacent equal blocks.
        let mut merged: Vec<(usize, usize, usize)> = Vec::new();
        let (mut i1, mut j1, mut k1) = (0, 0, 0);
        for (i2, j2, k2) in blocks {
            if i1 + k1 == i2 && j1 + k1 == j2 {
                k1 += k2;
            } else {
                if k1 > 0 {
                    merged.push((i1, j1, k1));
                }
                (i1, j1, k1) = (i2, j2, k2);
            }
        }
        if k1 > 0 {
            merged.push((i1, j1, k1));
        }
        merged.push((len_a, len_b, 0));
        merged
    }

    /// Gestalt similarity in `[0, 1]` (`difflib.ratio`).
    fn ratio(&self) -> f64 {
        let matches: usize = self.matching_blocks().iter().map(|block| block.2).sum();
        calculate_ratio(matches, self.a.len() + self.b.len())
    }

    /// Multiset-intersection upper bound on [`SequenceMatcher::ratio`]
    /// (`difflib.quick_ratio`).
    fn quick_ratio(&self) -> f64 {
        let mut full_count: HashMap<char, usize> = HashMap::new();
        for element in &self.b {
            *full_count.entry(*element).or_default() += 1;
        }
        let mut available: HashMap<char, usize> = HashMap::new();
        let mut matches = 0;
        for element in &self.a {
            let count = available
                .get(element)
                .copied()
                .unwrap_or_else(|| full_count.get(element).copied().unwrap_or(0));
            available.insert(*element, count.saturating_sub(1));
            if count > 0 {
                matches += 1;
            }
        }
        calculate_ratio(matches, self.a.len() + self.b.len())
    }

    /// Shorter-length upper bound on [`SequenceMatcher::ratio`]
    /// (`difflib.real_quick_ratio`).
    fn real_quick_ratio(&self) -> f64 {
        let (len_a, len_b) = (self.a.len(), self.b.len());
        calculate_ratio(len_a.min(len_b), len_a + len_b)
    }
}

/// The best `n` matches of `word` among `possibilities`
/// (`difflib.get_close_matches`).
///
/// A candidate qualifies when the `real_quick_ratio`, `quick_ratio` and
/// `ratio` upper-bound chain all reach `cutoff` (computed against the
/// candidate as the first sequence and `word` as the second, like the
/// pin's `set_seq2(word)` / `set_seq1(x)` pairing). Survivors sort by
/// decreasing score with ties towards the larger string (the pin's
/// `heapq.nlargest` order on `(score, candidate)` tuples; candidate order
/// never decides because the pinned sets hold unique entries), truncated
/// to `n`.
///
/// The `n >= 1` / `cutoff in [0.0, 1.0]` preconditions mirror the pin's
/// `ValueError` arms; every pinned call site passes a valid pair.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_hints::close_matches;
///
/// let words = ["ape", "apple", "peach", "puppy"];
/// assert_eq!(close_matches("appel", &words, 3, 0.6), vec!["apple".to_owned(), "ape".to_owned()]);
/// assert!(close_matches("xyz", &words, 3, 0.6).is_empty());
/// ```
pub fn close_matches<S: AsRef<str>>(
    word: &str,
    possibilities: &[S],
    n: usize,
    cutoff: f64,
) -> Vec<String> {
    let mut scored: Vec<(f64, String)> = Vec::new();
    for candidate in possibilities {
        let text = candidate.as_ref();
        let matcher = SequenceMatcher::new(text, word);
        if matcher.real_quick_ratio() < cutoff || matcher.quick_ratio() < cutoff {
            continue;
        }
        let score = matcher.ratio();
        if score >= cutoff {
            scored.push((score, text.to_owned()));
        }
    }
    // `heapq.nlargest(n, ...)` on `(score, candidate)` tuples: decreasing
    // score, then decreasing candidate. `total_cmp` matches `<`/`>` on
    // these finite scores.
    scored.sort_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| right.1.cmp(&left.1))
    });
    scored.truncate(n);
    scored.into_iter().map(|(_, text)| text).collect()
}

/// The `resolve_sidereal_mode` hint suffix (`Did you mean: a, b?`).
///
/// The pin matches `value.strip().upper()` against the `SiderealMode`
/// members (`n=3`, `cutoff=0.5`); `upper` is that stripped upper-case word
/// and `modes` the member spellings. Returns `""` when nothing is close,
/// like the pin's empty-`close` arm.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_hints::sidereal_hint;
///
/// let modes = ["LAHIRI", "FAGAN_BRADLEY", "RAMAN"];
/// assert_eq!(sidereal_hint("LAHIR", &modes), " Did you mean: LAHIRI?");
/// assert_eq!(sidereal_hint("ZZZ", &modes), "");
/// ```
pub fn sidereal_hint(upper: &str, modes: &[&str]) -> String {
    let close = close_matches(upper, modes, 3, 0.5);
    if close.is_empty() {
        String::new()
    } else {
        format!(" Did you mean: {}?", close.join(", "))
    }
}

/// The `info literals` miss suffix (` (did you mean 'x'?)`).
///
/// The pin matches the raw (unstripped) `name` against the table names
/// (`n=1`, default `cutoff=0.6`). Returns `""` when nothing is close.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_hints::info_literal_hint;
///
/// let tables = ["SiderealMode", "HousesSystemIdentifier"];
/// assert_eq!(
///     info_literal_hint("Sidereal", &tables),
///     " (did you mean 'SiderealMode'?)"
/// );
/// assert_eq!(info_literal_hint("zzz", &tables), "");
/// ```
pub fn info_literal_hint(name: &str, tables: &[&str]) -> String {
    match close_matches(name, tables, 1, 0.6).first() {
        Some(suggestion) => format!(" (did you mean {}?)", py_repr(suggestion)),
        None => String::new(),
    }
}

/// The `introspect._coerce_literal` hint suffix (` (did you mean 'x'?)`).
///
/// The pin matches the raw CLI string against the stringified `Literal`
/// choices (`n=1`, default `cutoff=0.6`); `choices` carries those
/// stringified members. Returns `""` when nothing is close.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_hints::literal_choice_hint;
///
/// let choices = ["ptolemy", "naibod"];
/// assert_eq!(literal_choice_hint("ptolem", &choices), " (did you mean 'ptolemy'?)");
/// assert_eq!(literal_choice_hint("zzz", &choices), "");
/// ```
pub fn literal_choice_hint(raw: &str, choices: &[&str]) -> String {
    match close_matches(raw, choices, 1, 0.6).first() {
        Some(suggestion) => format!(" (did you mean {}?)", py_repr(suggestion)),
        None => String::new(),
    }
}

/// The full `introspect._coerce_literal` miss text for string choices.
///
/// The pin raises ``f"{raw!r} is not a valid choice; choose from
/// {choices}{hint}"`` where `choices` renders as a Python list and `hint`
/// is [`literal_choice_hint`]. String members render with `py_repr` (the
/// shared CPython-`repr` quoting in `crate::call::cli_validation`), which is what
/// the pin's list rendering carries verbatim for strings. Callers supply
/// string-only choices.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_hints::literal_choice_error;
///
/// assert_eq!(
///     literal_choice_error("ptolem", &["ptolemy", "naibod"]),
///     "'ptolem' is not a valid choice; choose from ['ptolemy', 'naibod'] (did you mean 'ptolemy'?)"
/// );
/// ```
pub fn literal_choice_error(raw: &str, choices: &[&str]) -> String {
    let rendered: Vec<String> = choices.iter().map(|choice| py_repr(choice)).collect();
    format!(
        "{} is not a valid choice; choose from [{}]{}",
        py_repr(raw),
        rendered.join(", "),
        literal_choice_hint(raw, choices)
    )
}

/// Profile-name suggestions for a store miss (`n=5`, `cutoff=0.4`).
///
/// The pin matches the `resolve_path` spec against `list_profiles()` (the
/// sorted store names). The caller supplies those names.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_hints::profile_suggestions;
///
/// let names = ["ada", "ada-natal", "bob"];
/// assert_eq!(
///     profile_suggestions("ada-nata", &names),
///     vec!["ada-natal".to_owned(), "ada".to_owned()]
/// );
/// assert!(profile_suggestions("zzz", &names).is_empty());
/// ```
pub fn profile_suggestions<S: AsRef<str>>(spec: &str, names: &[S]) -> Vec<String> {
    close_matches(spec, names, 5, 0.4)
}

/// The full `profiles.ProfileNotFound` message.
///
/// The pin reports ``f"No profile named {spec!r} and no such
/// file.{suffix}"`` with `suffix` set when [`profile_suggestions`] is
/// non-empty. The caller supplies the names for the suggestion.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_hints::profile_not_found_message;
///
/// assert_eq!(
///     profile_not_found_message("ada-nata", &["ada-natal"]),
///     "No profile named 'ada-nata' and no such file. Did you mean: ada-natal?"
/// );
/// assert_eq!(
///     profile_not_found_message("zzz", &[]),
///     "No profile named 'zzz' and no such file."
/// );
/// ```
pub fn profile_not_found_message(spec: &str, suggestions: &[&str]) -> String {
    let suffix = if suggestions.is_empty() {
        String::new()
    } else {
        format!(" Did you mean: {}?", suggestions.join(", "))
    };
    format!(
        "No profile named {} and no such file.{suffix}",
        py_repr(spec)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gestalt_ratio_matches_documented_values() {
        // `difflib.SequenceMatcher(None, "abcd", "bcde").ratio() == 0.75`.
        assert_eq!(SequenceMatcher::new("abcd", "bcde").ratio(), 0.75);
        assert_eq!(SequenceMatcher::new("abcd", "bcde").quick_ratio(), 0.75);
        assert_eq!(SequenceMatcher::new("abcd", "bcde").real_quick_ratio(), 1.0);
    }

    #[test]
    fn identical_and_empty_pairs_score_one() {
        assert_eq!(SequenceMatcher::new("abc", "abc").ratio(), 1.0);
        assert_eq!(SequenceMatcher::new("", "").ratio(), 1.0);
        assert_eq!(SequenceMatcher::new("abc", "").ratio(), 0.0);
    }

    #[test]
    fn doctest_shape_orders_by_score_then_string() {
        // `difflib.get_close_matches("appel", ["ape", "apple", "peach", "puppy"])`.
        let words = ["ape", "apple", "peach", "puppy"];
        assert_eq!(
            close_matches("appel", &words, 3, 0.6),
            vec!["apple".to_owned(), "ape".to_owned()]
        );
    }

    #[test]
    fn sidereal_hint_joins_up_to_three() {
        let modes = ["LAHIRI", "LAHIRI_1940", "LAHIRI_ICRC", "RAMAN"];
        let hint = sidereal_hint("LAHIRI_1", &modes);
        assert!(hint.starts_with(" Did you mean: "), "{hint}");
        assert!(hint.ends_with('?'), "{hint}");
        assert!(hint.split(", ").count() <= 3, "{hint}");
    }

    #[test]
    fn profile_message_shapes_match_pin() {
        assert_eq!(
            profile_not_found_message("ada", &["ada-natal", "ada2"]),
            "No profile named 'ada' and no such file. Did you mean: ada-natal, ada2?"
        );
        assert_eq!(
            profile_not_found_message("ada", &[]),
            "No profile named 'ada' and no such file."
        );
    }

    #[test]
    fn choice_error_lists_members_python_style() {
        assert_eq!(
            literal_choice_error("xx", &["aa", "bb"]),
            "'xx' is not a valid choice; choose from ['aa', 'bb']"
        );
    }
}
