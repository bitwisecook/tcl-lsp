# wdict

Random programs on dictionaries, run by `tclvm` and by the standalone runtime (`run_script`) and compared with tclsh 8.5 to 9.1.
Every step runs in `catch` and prints its result and every variable.

- `p.py`: small dictionaries. Order after `dict unset` and `dict set` of the same key, values shared by variables, lists, arrays, arguments
  and inner dictionaries, changes inside `dict for` over the same variable, duplicate keys, `dict with` and `dict update` with errors.
- `big.py`: the same kind of steps on 20 to 130 keys, and string commands on long texts with wide characters.

Run them from this folder, with the builds as `../../bin/tclvm-NAME` and `../../bin/run_script-NAME`:

```bash
SEED=1 N=1000 python3 p.py 8.6 NEW OLD
SEED=7 N=300 python3 big.py 8.6 NEW OLD
```

Each takes about 100 seconds on four cores. `WORSE` must be 0.

| Build, seed 1, 1,000 programs | 8.5 | 8.6 | 9.0 | 9.1 |
| --- | --- | --- | --- | --- |
| `tclvm` wrong, 38c5d675d0 and 3313081132 | 23 | 16 | 17 | 26 |
| standalone wrong, both | 95 | 99 | 100 | 109 |

`big.py`, seed 7, 300 programs: 0 wrong on all four releases.
