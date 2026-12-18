# usage: tclshX oracle_driver.tcl fixture.tcl ; prints a final "RESULT" line.
set ::EV {}
rename lindex ::__lindex
rename string ::__string
rename lrange ::__lrange
proc lindex args {
    if {[llength $args] == 2} {
        set l [::__lindex $args 0]; set i [::__lindex $args 1]
        if {[::__string is integer -strict $i] && $i >= [llength $l]} {
            lappend ::EV "W230:$i>=[llength $l]"
        }
    }
    eval [::__lindex [list ::__lindex] 0] $args
}
proc lrange {l a b} {
    if {[::__string is integer -strict $a] && $a >= [llength $l]} { lappend ::EV "W230:lrange$a>=[llength $l]" }
    ::__lrange $l $a $b
}
proc string {sub args} {
    if {$sub eq "index" && [llength $args] == 2} {
        set s [::__lindex $args 0]; set i [::__lindex $args 1]
        if {[::__string is integer -strict $i] && $i >= [::__string length $s]} {
            lappend ::EV "W232:$i>=[::__string length $s]"
        }
    }
    eval [list ::__string $sub] $args
}
set fh [open [::__lindex $argv 0]]; set src [read $fh]; close $fh
set rc [catch {uplevel #0 $src} msg]
if {[::__string match "*out of range*" $msg]} { lappend ::EV "W231:err" }
set msg [::__string map [list \n { } \r { }] $msg]
puts "\nRESULT rc=$rc EV=[join $::EV ,] MSG=[::__string range $msg 0 90]"
