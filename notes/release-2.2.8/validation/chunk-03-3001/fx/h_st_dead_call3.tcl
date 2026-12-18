puts "FXMARK h_st_dead_call3"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 7; proc rd {} {variable n; set n}}
proc q {f} {set n 1; set r [ns::rd]; set n 2; return "$r $n"}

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

