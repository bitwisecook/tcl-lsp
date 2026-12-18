puts "FXMARK h_st_dead_trace3"
set ::n 0
namespace eval ns {variable n 0}
proc q {f} {set n 1; trace add variable n unset {apply {{a b c} {puts U}}}; unset n; return done}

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

