proc Make {} {set absent 1}
rename Make {}
catch {Make}
puts $absent
