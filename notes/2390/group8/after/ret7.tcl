proc p {a} {if {$a} {return 1}; return 2}
puts [p 0]
set r [catch {p maybe} m]
puts "$r $m"
