proc p {c} {set b 2; if {$c} {puts $b}; return ok}
proc q {c} {set b 3; if {$c} {puts $b}; return ok}
puts [p 1][q 1][p 0][q 0]
