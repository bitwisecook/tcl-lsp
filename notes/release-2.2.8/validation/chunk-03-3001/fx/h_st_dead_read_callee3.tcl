puts "FXMARK h_st_dead_read_callee3"
set ::n 0
namespace eval ns {variable n 0}
proc rd {nm} {upvar 1 $nm x; set x}
proc q {f} {set n 1; puts [rd n]; set n 2; puts [rd n]; return $n}

proc dump {} {
    set o {}
    foreach v {::n ::ns::n} {
        if {[info exists $v]} {lappend o "$v=[set $v]"} else {lappend o "$v=-"}
    }
    return $o
}
foreach f {0 1} {
    set rc [catch {q $f} r]
    puts "f=$f rc=$rc r=<$r> [dump]"
}

