proc p {c} {set a(k) 1; if {$c} {unset a}; if {[info exists a(k)]} {puts $a(k)}}
p 1
