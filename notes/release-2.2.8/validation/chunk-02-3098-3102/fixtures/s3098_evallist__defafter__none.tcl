catch {Make}
proc Make {} {eval [list set ::absent 1]}
puts $absent
