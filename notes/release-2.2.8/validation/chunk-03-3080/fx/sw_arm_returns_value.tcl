proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {return $r}}; return end}
puts [p a]
puts [p z]
