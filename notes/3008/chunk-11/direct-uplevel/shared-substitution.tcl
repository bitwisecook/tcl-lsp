proc frame_summary {frame} {
    set file {}
    if {[dict exists $frame file]} {set file [file tail [dict get $frame file]]}
    return [list [dict get $frame type] [dict get $frame line] $file]
}
puts [frame_summary [uplevel 0 {info frame 0}]]
puts [frame_summary [uplevel 0 {
    info frame 0
}]]
set body {info frame 0}
puts [frame_summary [uplevel 0 $body]]
proc compiled {} {uplevel #0 {info frame 0}}
puts [frame_summary [compiled]]
set levels 0
puts [frame_summary [uplevel {*}$levels {info frame 0}]]
puts [frame_summary [uplevel 0 {*}[list {info frame 0}]]]
eval {puts [frame_summary [uplevel 0 {info frame 0}]]}
set evalCmd eval
puts [frame_summary [$evalCmd {uplevel 0 {info frame 0}}]]
eval {puts [frame_summary [set n 1; uplevel 0 {info frame 0}]]}
