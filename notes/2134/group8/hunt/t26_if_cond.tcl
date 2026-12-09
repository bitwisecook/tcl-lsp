proc p {a} {if {$a} {return 1}; return 2}
if {[catch {p maybe}]} {puts bad}
puts [p 0]
