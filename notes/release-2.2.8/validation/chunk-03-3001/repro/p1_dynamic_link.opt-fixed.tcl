proc linkg {} {uplevel 1 {global n}}
proc ginc {} {global n; incr n}
set ::n 0
proc q {} {set c linkg; linkg; set n 1; ginc; return 1}
puts [q]


# -------------
# optimised: 2 rewrite(s)
# O102  Forward literal load of 'c' from its single reaching definition
# O100  Fold return of constant variable
