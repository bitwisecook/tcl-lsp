# Loop-selected caller writes with a duplicate formal

The reference helper declares `{names names value}` and receives `{first} {second} 1`. Every pinned Tcl shell reports existence as `1 0`. The first caller variable has value 1. The second was never written, and reading it returns the expected missing-variable error. Each shell runs both controls. The raw stdout, stderr, exit status and patchlevel are included.

The regression-only product commit `3823b3c0` failed because W210 did not report the absent second variable. The scoped repair `e44f76bc` reuses the first-formal lookup already used for single caller targets. [Fail-first output](fail-first.log)
