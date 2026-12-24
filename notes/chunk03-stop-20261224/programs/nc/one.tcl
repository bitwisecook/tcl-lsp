proc p {c d} {set b "x$d"; if {$c} {puts $b}; return ok}
proc q {c d} {set b "y$d"; if {$c} {puts $b}; return ok}
puts [p 1 1][q 1 1][p 0 1][q 0 1]
