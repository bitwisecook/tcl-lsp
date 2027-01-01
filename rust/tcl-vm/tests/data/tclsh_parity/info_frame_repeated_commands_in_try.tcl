# Equal commands on the lines of an inlined `try` or `catch` body (#3796).
if {[catch {info frame 0}]} {
    puts "no info frame"
    exit
}
proc show {frame} {
    set out {}
    foreach key {type line proc cmd} {
        if {[dict exists $frame $key]} {lappend out [dict get $frame $key]}
    }
    return $out
}
if {[info commands try] eq ""} {exit}
proc p {} {
    try {
        set a 1
        puts [dict get [info frame 0] line]
        list [puts [dict get [info frame 0] line]]
        puts [dict get [info frame 0] line]; puts [dict get [info frame 0] line]
        list [puts [dict get [info frame 0] line]] \
           [puts [dict get [info frame 0] line]]
        error a
    } on error {m o} {
        puts [dict get [info frame 0] line]
        puts [dict get [info frame 0] line]
    } finally {
        puts [dict get [info frame 0] line]
        puts [dict get [info frame 0] line]
    }
    puts [dict get [info frame 0] line]
    catch {
        puts [dict get [info frame 0] line]
        puts [dict get [info frame 0] line]
    }
    puts [dict get [info frame 0] line]
}
p
proc e {} {try {
  set a [list [info frame 0] \
     [nosuch]]
 } finally {set b 1}}
catch e; puts $::errorInfo
proc folded {} {
    set z \
        1
    try {
        puts [show [info frame 0]]; puts [show [info frame 0]]
        catch {
            list [info frame 0] \
                [puts [show [info frame 0]]]
            puts [show [info frame 0]]
        }
    } finally {puts [show [info frame 0]]; puts \
            [show [info frame 0]]}
}
folded
