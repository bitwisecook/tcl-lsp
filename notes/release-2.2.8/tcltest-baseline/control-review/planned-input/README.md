# Planned body named inputs

The fail-first compiler test reports a false W210 for d after a successful dictionary body unsets it. Both native Tcltest controls pass on Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Tcl 8.4 has no dict command. The second fixture confirms a missing dictionary errors before the body runs.

At `972f70da`, named input reads run after eager Tcl substitutions and before the selected body. The body then runs with the existing clause facts. Output effects and completion handling follow it. All 20 focused compiler checks passed. Independent source review found no concrete regression. [Passing controls](passing-972f70da.log)
