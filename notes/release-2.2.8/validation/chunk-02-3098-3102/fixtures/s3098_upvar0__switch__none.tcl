proc Make {} {upvar #0 absent a; set a 1}
switch x {x {Make} default {}}
puts $absent
