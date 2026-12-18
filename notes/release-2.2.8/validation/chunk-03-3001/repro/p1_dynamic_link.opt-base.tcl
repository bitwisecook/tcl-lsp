proc linkg {} {uplevel 1 {global n}}
proc ginc {} {global n; incr n}
set ::n 0
proc q {} {set c linkg; linkg; set n 1; ginc; return $n}
puts [q]


# -------------
# optimised: 1 rewrite(s)
# O102  Forward literal load of 'c' from its single reaching definition
