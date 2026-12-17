CLI==LSP rows: 60/60
| fixture | W123 (line0:col0, 0-based) CLI=LSP on all 5 profiles | other codes | nav: needle -> definition count (hover) | vs eb43eccf receipt |
|---|---|---|---|---|
| original-report | 5:21 | none | `{ helper }`->0 (NO_HOVER) | identical diagnostics; nav identical |
| renamed-target | 7:17 | (('W302', 7, 10), ('W113', 9, 5)) | `{builtin_format %d 7}`->0 (NO_HOVER); `[builtin_format %b 5]`->1 (OK) | identical diagnostics; nav identical |
| plain-proc | 3:17 | (('W302', 3, 10),) | `{helper}`->0 (NO_HOVER) | identical diagnostics; nav identical |
| revived-target | 7:17 | (('W113', 12, 5),) | `{builtin_format %d 7}`->0 (OK); `[builtin_format %b 9]`->1 (OK) | identical diagnostics; nav identical |
| alias-retirement | 4:13 | none | `[forwarded live]`->0 (NO_HOVER); `{forwarded retired}`->0 (NO_HOVER); `[forwarded revived]`->1 (OK) | identical diagnostics; nav identical |
| class-retirement | 3:13 | VARIES | `{::Sample new}`->0 (OK) | identical diagnostics; nav identical |
| conditional-retirement |  | none | `[helper]`->1 (OK) | identical diagnostics; nav identical |
| rename-chain | 5:13, 8:13 | none | `[::saved before]`->1 (OK); `[::current moved]`->1 (OK); `{::saved gone}`->0 (NO_HOVER); `{::current retired}`->0 (NO_HOVER) | identical diagnostics; tcl8.4:[::current moved] hover NO_HOVER->OK; tcl8.4:[::saved before] hover NO_HOVER->OK; tcl8.5:[::current moved] hover NO_HOVER->OK; tcl8.5:[::saved before] hover NO_HOVER->OK; tcl8.6:[::current move |
| bare-proc-gap | 3:13 | (('W302', 3, 6),) | `{helper}`->0 (OK); `[helper]`->1 (OK) | identical diagnostics; nav identical |
| bare-alias-gap | 4:13 | (('W302', 4, 6),) | `{forwarded retired}`->0 (NO_HOVER); `[forwarded revived]`->1 (OK) | identical diagnostics; nav identical |
| bare-class-gap | 2:13 | VARIES | `{Sample new}`->0 (OK); `[Sample new]`->1 (OK) | identical diagnostics; nav identical |
| bare-rename-chain | 5:13, 7:13 | (('W302', 5, 6), ('W302', 7, 6)) | `[saved before]`->1 (OK); `[current moved]`->1 (OK); `{saved gone}`->0 (NO_HOVER); `{current retired}`->0 (NO_HOVER) | identical diagnostics; tcl8.4:[current moved] hover NO_HOVER->OK; tcl8.4:[saved before] hover NO_HOVER->OK; tcl8.5:[current moved] hover NO_HOVER->OK; tcl8.5:[saved before] hover NO_HOVER->OK; tcl8.6:[current moved] hover N |
total W123 over 60 rows: 65
