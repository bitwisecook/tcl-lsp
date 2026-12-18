puts "FXMARK h_var_by_callee_nsup"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}
proc linkit {} {uplevel 1 {namespace upvar ns n n}}
proc q {f} {linkit; set n 1; ns::inc; return $n}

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

