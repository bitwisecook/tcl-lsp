# A trace on an array, fired for an element that does not exist yet: the
# callback's own accesses to that element fire nothing, and those to another
# element do.
proc show {label script} {
    global log
    set log {}
    set status [catch {uplevel #0 $script} result]
    puts [list $label $status $result $log]
}
proc note {name1 name2 op} {
    global log
    lappend log $name1 $name2 $op
    if {[llength $log] > 30} {error "too deep"}
}

array set lazy {}
proc fill {name1 name2 op} {
    note $name1 $name2 $op
    global lazy
    if {[info exists lazy($name2)]} return
    if {$name2 eq "a"} {set lazy(a) [list from $lazy(b)]} else {set lazy($name2) $name2}
}
trace add variable lazy read fill
show read-fills {set lazy(a)}
show read-again {set lazy(a)}
show read-other {list $lazy(c) $lazy(b)}

array set looked {}
proc look {name1 name2 op} {
    note $name1 $name2 $op
    global looked
    lappend ::log [info exists looked($name2)] [catch {set looked($name2)}]
}
trace add variable looked read look
show read-missing {catch {set looked(x)}}
show exists-missing {info exists looked(x)}

array set stored {}
proc store {name1 name2 op} {
    note $name1 $name2 $op
    global stored
    append stored($name2) !
    if {$name2 eq "a"} {set stored(b) nested}
}
trace add variable stored write store
show write-new {set stored(a) 1; list $stored(a) $stored(b)}
show append-new {append stored(c) 1; set stored(c)}
show lappend-new {lappend stored(d) 1; set stored(d)}
show incr-new {catch {incr stored(e)}; set stored(e)}

array set linked {}
proc link {name1 name2 op} {
    note $name1 $name2 $op
    upvar #0 linked($name2) one
    if {![info exists one]} {set one linked}
}
trace add variable linked {read write} link
show read-through-link {set linked(a)}
show link-to-missing {
    proc through {} {upvar #0 linked(z) z; set z}
    through
}

array set dropped {}
proc drop {name1 name2 op} {
    note $name1 $name2 $op
    global dropped
    unset -nocomplain dropped($name2)
    if {$op eq "read"} {set dropped($name2) again}
}
trace add variable dropped read drop
show read-unsets {set dropped(a)}
