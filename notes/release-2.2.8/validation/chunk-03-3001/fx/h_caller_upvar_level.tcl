puts "FXMARK h_caller_upvar_level"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {global n; incr n}
proc q {f} {set n 1; ginc; return $n}
proc qq {f} {upvar 1 n n; q $f}
proc q0 {f} {qq $f}

proc dump {} {
    set o {}
    foreach v {::n ::ns::n} {
        if {[info exists $v]} {lappend o "$v=[set $v]"} else {lappend o "$v=-"}
    }
    return $o
}
foreach f {0 1} {
    set rc [catch {q0 $f} r]
    puts "f=$f rc=$rc r=<$r> [dump]"
}

