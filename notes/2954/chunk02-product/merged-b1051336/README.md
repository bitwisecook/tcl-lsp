# Clean merged W210 existence replay on b1051336

Fresh CLI and language server binaries were built in an empty Cargo target at commit b1051336ca7185752f88791aa763386012543bda. All 340 native comparisons matched. The five Tcl profiles matched 280 CLI warning names and all 85 C213 source anchors. The 56 settled Tcl 8.6 LSP pairs match the CLI. There are zero suppressed W210 rows.

C33's W211 controls pass. One supplemental C33 W210 retains the enclosing computed-key anchor. The ordered unbind and nested existence controls pass.
