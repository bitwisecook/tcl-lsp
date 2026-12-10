# BIG-IP question index

One file per question; the full index and the README on how to ask and answer are on the `bigip-21-question-answers` branch; only the questions landed here are listed. Status values: `open`, `partly answered`, `answered on <release>`, `needs an owner decision`.

| Question | Status | Asked by |
|---|---|---|
| [What does `format %c` of negative and large values produce under TMM and scriptd?](format-c-negative.md) | answered on 21.1 | `docs/work/name-handling/plan.md` Q27 |
| [What do `format %#x 0` and `format %#o 8` print?](format-alternate-forms.md) | answered on 21.1 | `docs/work/name-handling/plan.md` Q29 |
| [Do `clock add`, `clock format %Ez` and `clock scan -format` exist on the appliance?](clock-forms.md) | answered on 21.1 | `docs/work/name-handling/plan.md` Q30 |
| [How many characters does `string length` count for non-ASCII text in TMM and scriptd, and which literals can a rule contain?](string-character-model.md) | answered on 21.1 | `docs/work/name-handling/plan.md` Q28; `docs/work/name-handling/bigip-name-checks.md` section 6 item 11 (issue #2151); item 23 (TS-05) |
| [What do `1 << 70` and related shifts give on the appliance?](expr-wide-shift.md) | answered on 21.1 | `docs/work/name-handling/bigip-name-checks.md` section 6 item 10 |
| [Does a prefix operator bind tighter than an iRules word comparison?](expr-prefix-operator-grouping.md) | answered on 21.1 | `docs/work/name-handling/bigip-name-checks.md` section 6 item 12 |
| [Do `~`, unary `-` and unary `+` bind tighter than an iRules word comparison, as `!` and `not` do?](expr-other-prefix-operators-before-word-comparison.md) | open | issue #2165 (group 15 audit); follows `expr-prefix-operator-grouping.md` |
| [Do constant integer expressions fold by the 8.4 rule (octal leading zero) in every F5 context?](expr-constant-integers.md) | answered on 21.1 | `docs/work/name-handling/bigip-name-checks.md` section 6 item 13 |
| [Does `expr {1e308 * 10}` raise or give `Inf`?](expr-double-overflow.md) | answered on 21.1 | `docs/work/name-handling/bigip-name-checks.md` section 6 item 14 |
| [Do the word comparison operators work on literals, and outside iRules?](expr-word-operators.md) | answered on 21.1 | `docs/work/name-handling/bigip-name-checks.md` section 6 item 15 and item 22 (TS-04) |
