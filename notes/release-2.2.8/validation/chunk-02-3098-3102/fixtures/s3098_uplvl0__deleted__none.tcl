proc Make {} {uplevel #0 {set absent 1}}
rename Make {}
catch {Make}
puts $absent
