namespace eval ens {proc l {} {uplevel 1 {global n}}; namespace export l; namespace ensemble create}
proc ginc {} {global n; incr n}
set ::n 0
proc q {} {ens l; set n 1; ginc; return 1}
puts [q]


# -------------
# optimised: 1 rewrite(s)
# O100  Fold return of constant variable
