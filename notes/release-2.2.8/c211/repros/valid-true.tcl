proc p {a} {if {$a} {return 1}; return 2}
if {[catch {p 1}]} {puts bad}
puts [p 0]
