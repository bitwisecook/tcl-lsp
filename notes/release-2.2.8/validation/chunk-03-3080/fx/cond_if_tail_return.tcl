proc p {c} {set r 0; if {$c || [set r 1]} {}; return $r}
puts [p 1]
puts [p 0]
