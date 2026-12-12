proc p {a} {if {$a} {return 1}; return 2}
if {[catch {error direct}]} {puts bad}
puts [p 0]
