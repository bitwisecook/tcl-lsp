puts "FXMARK h_st_sink1"
set ::n 0
namespace eval ns {variable n 0}
proc q {f} {set n [expr {1+2}]; if {$f} {return $n}; return 0}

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

