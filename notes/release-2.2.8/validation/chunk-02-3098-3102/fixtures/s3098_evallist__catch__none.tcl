proc Make {} {eval [list set ::absent 1]}
catch {Make}
puts $absent
