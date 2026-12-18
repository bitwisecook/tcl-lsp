set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
while {0} {Make}
puts $absent
