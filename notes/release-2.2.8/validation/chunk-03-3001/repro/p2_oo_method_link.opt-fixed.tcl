oo::class create C {method l {} {uplevel 1 {global n}}}
C create o
proc ginc {} {global n; incr n}
set ::n 0
proc q {} {o l; set n 1; ginc; return 1}
puts [q]


# -------------
# optimised: 1 rewrite(s)
# O100  Fold return of constant variable
