proc Make {} {uplevel #0 {set absent 1}}
while {0} {Make}
puts $absent
