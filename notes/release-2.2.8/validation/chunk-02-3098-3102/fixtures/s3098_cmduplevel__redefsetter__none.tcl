proc Make {args} {}
Make
set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
Make
puts $absent
