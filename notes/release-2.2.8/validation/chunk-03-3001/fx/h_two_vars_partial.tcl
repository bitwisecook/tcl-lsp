puts "FXMARK h_two_vars_partial"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 0; variable m 0; proc inc {} {variable n m; incr n; incr m}}
proc q {f} {global m; set n 1; set m 2; ns::inc; return "$n $m"}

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

