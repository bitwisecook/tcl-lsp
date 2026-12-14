proc f {k} { if {[info exists Params($k)]} { puts hi } }
f k
puts done
