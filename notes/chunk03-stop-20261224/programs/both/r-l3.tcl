proc p {x} {set n 1; if {$x} {puts $n}; catch {set n 3}}
p 0
p 1
