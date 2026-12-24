# Shortened iRule words on BIG-IP 21.1.0.4 (2026-12-24)

154 command forms: the original, the output of `tcl minify` (default tier) and of `tcl minify --aggressive`,
each loaded as an iRule and run. The result is
[#3490](https://github.com/bitwisecook/tcl-lsp/issues/3490).

| File | Content |
|---|---|
| `abbr.py` | writes the forms and minifies them (`L.json`: `o` original, `d` default, `a` aggressive) |
| `abrun.py` | loads and runs them (`about.json`: refusals by the loader, `abrun.json`: value of each form) |
| `load.sh`, `runvs.sh`, `srv.py` | load a rule; attach it to a virtual server and send traffic; the pool member |

Addresses are replaced by documentation addresses, and the SSH configuration is not here.
