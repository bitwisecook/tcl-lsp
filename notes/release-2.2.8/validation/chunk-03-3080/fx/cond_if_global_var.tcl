set r 0
proc p {c} {global r; if {$c || [set r 1]} {}}
p 1
puts $r
p 0
puts $r
