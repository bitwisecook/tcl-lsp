proc Make {} {upvar 1 absent a; set a 1}
rename Make {}
catch {Make}
puts $absent
