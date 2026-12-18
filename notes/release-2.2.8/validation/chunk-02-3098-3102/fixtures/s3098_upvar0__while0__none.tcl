proc Make {} {upvar #0 absent a; set a 1}
while {0} {Make}
puts $absent
