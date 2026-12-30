# whide

Random programs for the optimiser on scripts that a command runs without showing them.

- `h...` programs: a variable is written, read or unset by a script, template or expression that stands in brackets, in an expanded word,
  in a variable, in an alias or in a callback (#3344).
- `g...` programs: a procedure reads or writes a global through the text, script, template or name in its argument (#3406).

`opt` and `opt --profile full` output must print what the original prints. Run it from this folder, with builds as `../../bin/tcl-NAME`:

```bash
SEED=1 N=1000 python3 p.py 8.6 NEW OLD
```

It takes about 30 seconds on four cores. `WORSE` must be 0.

| Seed, release | 1, 8.6 | 2, 9.0 | 3, 8.4 | 4, 8.5 | 5, 9.1 |
| --- | --- | --- | --- | --- | --- |
| 7b2d43f20e (pull request 3) wrong | 31 | 51 | 55 | 53 | 47 |
| b5d6e41be4 (pull request 5, first joined head) wrong | 2 | 0 | 5 | 4 | 2 |

Small programs for what is left: `/mnt/project-files/release-2.2.8/whide/small/`.
