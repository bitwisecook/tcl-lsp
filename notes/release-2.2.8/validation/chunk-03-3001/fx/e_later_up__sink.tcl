puts "FXMARK e_later_up__sink"
set ::n 0
namespace eval ns {variable n 0}
proc q {f} {set n 1; set m [expr {$n + 5}]; ginc; return "$m $n"}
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

