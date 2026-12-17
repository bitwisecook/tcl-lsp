# Clean merged Tcltest replay on e8bf0787

Fresh CLI and language server binaries were built in an empty Cargo target at commit e8bf07872097b0287cb81ed4e9807223494c207f. All 100 source positions match across five Tcl profiles, with zero suppressed W210. The pinned Tcl oracle matched all 75 baseline and five supplemental native fixtures.

The replay also passed eight loop and trace controls, 40 CLI and ten settled LSP resolver-body comparisons, and the supplemental computed loop, declaration, array and dictionary controls. The component logs give their counts and the raw captures preserve the source coordinates.
