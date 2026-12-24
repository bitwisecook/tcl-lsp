set g 3
catch {namespace upvar :: g z}
set z 5
puts $g
