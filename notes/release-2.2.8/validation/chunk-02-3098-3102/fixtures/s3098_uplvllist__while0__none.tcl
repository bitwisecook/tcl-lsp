proc Make {} {uplevel 1 [list set absent 1]}
while {0} {Make}
puts $absent
