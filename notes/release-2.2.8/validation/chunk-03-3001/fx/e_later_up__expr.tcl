puts "FXMARK e_later_up__expr"
set ::n 0
namespace eval ns {variable n 0}
proc q {f} {set n 1; ginc; return [expr {$n + 1}]}
proc ginc {} {upvar 1 n x; incr x}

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

