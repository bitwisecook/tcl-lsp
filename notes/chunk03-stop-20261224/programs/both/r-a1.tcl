interp alias {} bump {} incr a(k)
proc p {x} {set a(k) 41; if {[bump]} {puts $a(k)}}
p 0
p 1
