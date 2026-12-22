## MODIFIED Requirements

### Requirement: Classic submission views display user nickname and lossless language name
The Classic submission list MUST display `nickname` (falling back to `username` when empty) in the user column, and Classic UI language displays MUST format `C++ 11` as `C++`, `C++ 11 With O2` as `C++ With O2`, `C 11` as `C`, and `C 11 With O2` as `C With O2` across editor, submission, admin, and monitor views while preferring lossless `language_name` over enabled-language lookup and defaulting the submission editor to `C++` (`C++ 11`) when available.

#### Scenario: Classic submission list and detail views render nickname and disabled historical language name
- **WHEN** `StatusIndex.vue` and `StatusDetail.vue` render submissions with `nickname = "Alice"`, `language_name = "C++ 11"`, `language_name = "C 11"`, or disabled historical `language_name = "C++ 11 (Legacy)"`
- **THEN** `StatusIndex.vue` displays `"Alice"` in the user column
- **AND** both views display `"C++"` for `"C++ 11"`, `"C"` for `"C 11"`, `"C++ With O2"` for `"C++ 11 With O2"`, `"C With O2"` for `"C 11 With O2"`, and `"C++ 11 (Legacy)"` verbatim for unmapped historical names

#### Scenario: Classic submission editor defaults to C++ and admin SPJ selector preserves canonical language name
- **WHEN** a user opens the code editor on a problem supporting `C++ 11` and `C++ 17`, or an admin selects `C++` as the SPJ checker language
- **THEN** the code editor displays `"C++"` / `"C"` labels and defaults to `C++ 11` (`C++`), falling back to `C++ 17` and then the first available language
- **AND** the admin SPJ selector displays `"C++"` / `"C++ With O2"` labels while submitting the canonical backend names `"C++ 11"` / `"C++ 11 With O2"`
