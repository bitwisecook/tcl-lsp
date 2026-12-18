proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
switch x {x {Make} default {}}
puts $absent
