proc f {a c} {set b $a; if {$c} {puts $b}; return ok}
puts [f 2 1][f 2 0]
