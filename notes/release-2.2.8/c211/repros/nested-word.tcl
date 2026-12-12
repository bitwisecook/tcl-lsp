proc p {a} {if {$a} {return 1}; return 2}
if {[catch {set value [p maybe]}]} {puts bad}
puts [p 0]
