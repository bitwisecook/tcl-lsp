# #3009: a builtin replaced earlier in the same command.
set y [list [proc ::expr args {return hijack}] [expr {1+1}]]
puts $y
