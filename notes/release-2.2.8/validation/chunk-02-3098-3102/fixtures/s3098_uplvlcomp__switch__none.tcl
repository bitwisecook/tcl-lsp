set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
switch x {x {Make} default {}}
puts $absent
