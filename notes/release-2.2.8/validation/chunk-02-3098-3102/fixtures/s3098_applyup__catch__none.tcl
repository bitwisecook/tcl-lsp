proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
catch {Make}
puts $absent
