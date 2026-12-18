proc Make {} {eval [list set ::absent 1]}
rename Make {}
catch {Make}
puts $absent
