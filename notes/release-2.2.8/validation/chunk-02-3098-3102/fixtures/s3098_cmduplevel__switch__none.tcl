set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
switch x {x {Make} default {}}
puts $absent
