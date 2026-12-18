set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
while {0} {Make}
puts $absent
