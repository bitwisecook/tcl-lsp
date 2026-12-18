proc Make {} {upvar #0 absent a; set a 1}
rename Make {}
catch {Make}
puts $absent
