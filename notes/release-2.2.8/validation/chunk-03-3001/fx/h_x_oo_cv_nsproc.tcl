puts "FXMARK h_x_oo_cv_nsproc"
set ::n 0
namespace eval ns {variable n 0}
oo::class create K {variable n; method q {f} {set n 1; ns::inc; return $n}}
namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}
K create k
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

