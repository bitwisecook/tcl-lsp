puts "FXMARK h_x_nseval_in_proc2"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}
proc q {f} {namespace eval ns {set n 1; inc; set r $n}; return $r}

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

