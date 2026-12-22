proc p {x} {set n 1; if {$x} {puts $n}; if {$x || [set n 2]} {puts k}}
p 0
p 1
