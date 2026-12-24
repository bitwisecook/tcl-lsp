proc p {c d} {set b "x$d"; if {$c} {puts $b}; return ok}
puts [p 1 1][p 0 1]
