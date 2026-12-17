proc p {c} {set r 0; if {$c || [set r 1]} {puts T}; puts done}
p 1
p 0
