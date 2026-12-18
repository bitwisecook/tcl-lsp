puts "FXMARK h_x_oo_objdefine_var"
set ::n 0
namespace eval ns {variable n 0}
oo::class create K {method inc {} {incr n}; method q {f} {set n 1; my inc; return $n}}
K create k
oo::objdefine k variable n
proc q {f} {k q $f}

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

