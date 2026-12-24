proc g {args} {yield; while 1 {yield fromcoro}}
proc main {} {
    coroutine string g
    if {[catch {string length abc} r]} {set r "error: $r"}
    puts $r
    puts [string length]
}
main
