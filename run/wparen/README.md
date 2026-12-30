# wparen

Literals in parentheses next to every operator, in both arms of `?:` and as function arguments (#3666). `SEED=61 N=1500 python3 p.py 8.6 NEW OLD`: WORSE must be 0. `spell.py NEW OLD`: 414 programs a release with text that looks like a number.

A changed text of the same error (same `errorCode`) doesn't count: `p.py` prints it as `text only` (steward, 30 December). Known ones, don't look at them again: `!$b` or `-$b` with a constant in place of `$b` (another command raises the same error), `1.50` for `1.5` in the operand of `>>`, "invalid octal number" for "non-numeric string".
