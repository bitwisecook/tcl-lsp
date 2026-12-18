proc Make {} {namespace eval :: {set absent 1}}
rename Make {}
catch {Make}
puts $absent
