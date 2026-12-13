# Tcl reference results for the engine parity queue

The reference scripts ran under Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The package and alias scripts also ran on the named Tcl 9.0.4 release, and the character-index scripts ran on Tcl 9.0.4 and 9.1b0. These are C Tcl results for the upcoming product comparisons. [Additional reference toolchains](../reference-toolchains.md)

- **#2189 C82**. New children select `latest` with `TCL_PKG_PREFER_LATEST` set, including an empty value. A child retains its selection when the variable changes. Tcl 8.4 lacks `package prefer`, and the upstream fixture uses `try`, available starting in Tcl 8.6. The lifecycle fixture also runs on Tcl 8.5. [Scripts and results](2189)
- **#2189 C83**. Registering `1.0` and then `1.0.0` leaves the first spelling in `package versions`. Querying either spelling returns the second script. [Equivalent-version fixture](2189/c83-equivalent.tcl)
- **#2189 C87**. All five Tcl releases accept a direct provide from the unknown callback. For the conflicting provide and loader, Tcl 8.4 and 8.5 keep the provided version and report a conflict. Tcl 8.6–9.1 run the loader and clear the conflicting provide. [Direct provide](2189/c87-direct-provide.tcl) [Loader control](2189/c87-provide-and-loader.tcl)
- **#2177 C58, C22 and C64**. The whole range compares equal to the supplementary literal across all seven references. Tcl 8.4 rejects `end-1` for `regexp -start` and `regsub -start`. Later releases select the last character. All seven return `{5 4}` for the past-end empty match and keep the original text for the corresponding substitution. `case` selects the arm on Tcl 8.4–8.6. Tcl 9 reports an unknown command. [Scripts and results](2177)
- **#2269 and #2275**. Qualified creation prints `1` then `b`. The short describe form prints the target and its recorded prefix. After rename, the original alias token remains in the query and listing. The child example prints `foo`, `foo`, and `x y` on all six references. [Reported scripts and controls](2269-2275)
- **C212**. Tcl 8.4 accepts `09` and `0x1p3` as doubles. Tcl 8.5 and 8.6 reject both. Tcl 9.0 and 9.1 accept `09` and reject `0x1p3`. [Exact double checks and source vector](c212)

Run each fixture in a separate interpreter process. Use the named extra executable where the issue includes a historical Tcl patchlevel.

```sh
env -u TCL_LIBRARY LC_ALL=C.UTF-8 LANG=C.UTF-8 "$reference_tclsh" "$fixture"
```
