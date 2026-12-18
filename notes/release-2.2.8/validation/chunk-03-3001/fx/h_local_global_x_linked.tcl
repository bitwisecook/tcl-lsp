puts "FXMARK h_local_global_x_linked"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable x 0; proc inc {} {variable x; incr x}}
proc q {f} {set x 1; global x; ns::inc; return $x}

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

