interp create child
child eval {proc child_proc {} {info frame 0}}
set frame [child eval child_proc]
set file {}
if {[dict exists $frame file]} {set file [file tail [dict get $frame file]]}
puts [list [dict get $frame type] [dict get $frame line] $file]
