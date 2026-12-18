puts "FXMARK h_x_uplevel0_body2"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {global n; incr n}
proc q {f} {uplevel #0 {set n 1; ginc; set r $n}; return $r}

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

