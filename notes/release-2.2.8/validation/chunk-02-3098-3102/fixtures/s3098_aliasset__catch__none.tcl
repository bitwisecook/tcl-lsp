interp alias {} Make {} set ::absent 1
catch {Make}
puts $absent
