proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
while {0} {Make}
puts $absent
