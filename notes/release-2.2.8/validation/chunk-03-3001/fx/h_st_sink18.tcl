puts "FXMARK h_st_sink18"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 0; proc inc {} {variable n; incr n; return $n}}
proc q {f} {set n 1; set n2 $n; ns::inc; return "$n2 $n"}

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

