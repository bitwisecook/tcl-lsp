puts "FXMARK h_caller_callee_link_oo2"
set ::n 0
namespace eval ns {variable n 0}
oo::class create C {method l {} {uplevel 1 {global n}}}
C create o
proc ginc {} {global n; incr n}
proc q {f} {set n 1; o l; ginc; return $n}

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

