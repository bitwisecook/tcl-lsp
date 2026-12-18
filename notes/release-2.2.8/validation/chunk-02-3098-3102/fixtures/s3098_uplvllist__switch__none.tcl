proc Make {} {uplevel 1 [list set absent 1]}
switch x {x {Make} default {}}
puts $absent
