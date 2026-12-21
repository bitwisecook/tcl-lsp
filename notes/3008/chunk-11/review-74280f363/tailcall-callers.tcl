proc summary {frame} {
    set owner {}
    if {[dict exists $frame proc]} {set owner [dict get $frame proc]}
    list [dict get $frame cmd] $owner
}
proc direct {} {tailcall info frame 0}
proc dynamic {} {
    set dispatch tailcall
    $dispatch info frame 0
}
proc nested {} {direct}
interp alias {} aliased {} direct
puts [list direct [summary [direct]]]
puts [list dynamic [summary [dynamic]]]
puts [list nested [summary [nested]]]
puts [list aliased [summary [aliased]]]
puts [list coroutine [summary [coroutine c direct]]]
