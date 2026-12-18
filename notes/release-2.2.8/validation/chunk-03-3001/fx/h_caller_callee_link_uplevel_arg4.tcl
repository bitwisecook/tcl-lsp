puts "FXMARK h_caller_callee_link_uplevel_arg4"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {global n; incr n}
proc runit {args} {uplevel 1 $args}
proc q {f} {runit global n; set n 1; ginc; return $n}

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

