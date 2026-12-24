# #3009: a builtin replaced inside a top-level loop.
proc r {} {rename expr _o; proc expr args {return R}}
foreach i {1 2} {if {$i == 1} {r}; set y [expr {1+1}]; puts y=$y}
puts done
