proc p {} {for {set i 0} {$i < 1} {incr i} {set r q}; return $r}
set command p
puts [$command]
