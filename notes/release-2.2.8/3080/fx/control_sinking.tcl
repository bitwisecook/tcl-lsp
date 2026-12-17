proc p {c} {set x [string repeat ab 3]; if {$c} {puts $x}; puts done}
p 1
p 0
