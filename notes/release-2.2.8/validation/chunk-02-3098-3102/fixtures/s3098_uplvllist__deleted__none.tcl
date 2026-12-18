proc Make {} {uplevel 1 [list set absent 1]}
rename Make {}
catch {Make}
puts $absent
