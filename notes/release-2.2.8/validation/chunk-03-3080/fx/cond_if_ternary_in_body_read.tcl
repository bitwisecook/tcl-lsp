proc p {c} {set r 0; if {$c ? 1 : [set r 2]} {puts $r} else {puts no$r}}
p 1
p 0
