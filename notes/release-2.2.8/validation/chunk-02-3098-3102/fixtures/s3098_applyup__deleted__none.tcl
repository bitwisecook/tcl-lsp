proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
rename Make {}
catch {Make}
puts $absent
