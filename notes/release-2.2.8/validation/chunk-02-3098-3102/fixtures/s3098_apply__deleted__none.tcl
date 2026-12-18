proc Make {} {apply {{} {set ::absent 1}}}
rename Make {}
catch {Make}
puts $absent
