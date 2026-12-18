puts "FXMARK e_nsvar__sink"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {proc inc {} {variable n; incr n}}
proc q {f} {set n 1; set m [expr {$n + 5}]; ns::inc; return "$m $n"}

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

