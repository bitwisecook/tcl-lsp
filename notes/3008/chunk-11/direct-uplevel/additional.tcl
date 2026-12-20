proc frame_summary {frame} {
    set file {}
    if {[dict exists $frame file]} {set file [file tail [dict get $frame file]]}
    return [list [dict get $frame type] [dict get $frame line] $file]
}
set empty {}
puts [list trailing-empty-expansion [frame_summary [uplevel 0 {info frame 0} {*}$empty]]]
interp debug {} -frame 1
proc debug_frames {} {uplevel #0 {info frame 0}}
puts [list same-command-debug-frame [frame_summary [debug_frames]]]
