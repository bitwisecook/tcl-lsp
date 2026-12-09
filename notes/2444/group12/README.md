# #2444 — group 12

Replayed together with #2443: see notes/2443/group12/README.md. `string cat` (72 bytes) and `lrepeat 100` both refuse with BudgetExceeded(ValueSize) under a 64-byte cap on TclVmEngine and RuntimeEngine at rust 14ab98ca7d. The 64-byte and 62-byte controls succeed.
