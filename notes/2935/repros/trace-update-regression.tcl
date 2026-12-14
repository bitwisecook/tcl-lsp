proc broken args {error STOP}
set rows {}
foreach verb {set incr lappend} {
    unset -nocomplain tv ::errorCode
    set tv 1
    trace add variable tv read broken
    set command [list $verb tv]
    if {$verb eq "lappend"} {
        lappend command value
    }
    set status [catch $command result]
    set ec absent
    if {[info exists ::errorCode]} {set ec $::errorCode}
    lappend rows [list $verb $status $result $ec]
}
puts [join $rows \n]
