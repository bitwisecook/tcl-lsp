proc Make {} {set c set; $c ::absent 1}
switch x {x {Make} default {}}
puts $absent
