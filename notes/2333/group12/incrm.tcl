proc ei {} { set l [split $::errorInfo \n]; set o {}; foreach x $l { if {[string match "*while executing*" $x] || [string match "*invoked from within*" $x]} break; lappend o [string trim $x] }; join $o { | } }
proc setup {st} {
    upvar 1 v v
    catch {unset v}
    switch $st { unset {} int {set v 5} word {set v x} dbl {set v 1.5} arr {set v(a) 1} big {set v 99999999999999999999} }
}
set c incr
foreach st {unset int word dbl arr big} {
    foreach inc {{} 2 abc 2.5 99999999999999999999 0x10} {
        # dynamic command (uncompiled path)
        setup $st
        set ::errorCode NONE
        if {$inc eq ""} { set rc [catch {$c v} r] } else { set rc [catch {$c v $inc} r] }
        puts [list cmd $st $inc $rc $r $::errorCode [expr {$rc ? [ei] : "-"}] [info exists v] [expr {[info exists v] && ![array exists v] ? $v : "-"}]]
        # compiled top-level, variable increment
        setup $st
        set ::errorCode NONE
        set z $inc
        if {$inc eq ""} { set rc [catch {incr v} r] } else { set rc [catch {incr v $z} r] }
        puts [list top $st $inc $rc $r $::errorCode [expr {$rc ? [ei] : "-"}] [info exists v] [expr {[info exists v] && ![array exists v] ? $v : "-"}]]
    }
}
proc pl {st inc} {
    setup $st
    set ::errorCode NONE
    if {$inc eq ""} { set rc [catch {incr v} r] } else { set rc [catch {incr v $inc} r] }
    list proc $st $inc $rc $r $::errorCode [expr {$rc ? [ei] : "-"}] [info exists v] [expr {[info exists v] && ![array exists v] ? $v : "-"}]
}
proc plit {st} {
    setup $st
    set ::errorCode NONE
    set rc [catch {incr v abc} r]
    list plit $st abc $rc $r $::errorCode [expr {$rc ? [ei] : "-"}] [info exists v]
}
foreach st {unset int word dbl arr big} {
    foreach inc {{} 2 abc 2.5 99999999999999999999 0x10} { puts [pl $st $inc] }
    puts [plit $st]
}
