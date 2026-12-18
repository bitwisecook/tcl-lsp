puts "FXMARK e_uplvar__while"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {uplevel 1 {variable n; incr n}}
proc q {f} {set n 1; set i 0; while {$i < 2} {incr i; ginc}; return $n}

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

