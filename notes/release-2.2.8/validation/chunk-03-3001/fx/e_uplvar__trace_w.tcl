puts "FXMARK e_uplvar__trace_w"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {uplevel 1 {variable n; incr n}}
proc q {f} {trace add variable n write {apply {{a b c} {puts W}}}; set n 1; ginc; return $n}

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

