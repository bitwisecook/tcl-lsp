namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}
proc q {} {set ns::n 1; ns::inc; return 1}
puts [q]


# -------------
# optimised: 1 rewrite(s)
# O100  Fold return of constant variable
