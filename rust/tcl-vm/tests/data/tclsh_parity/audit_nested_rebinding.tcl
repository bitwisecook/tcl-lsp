# #3009: a command rebound by a nested word is the one that runs.
proc tr args {puts TRACE; proc ::expr args {return hijack}}
set ::q 0
trace add variable ::q read tr
puts [list [set ::q] [expr {1+1}]]
