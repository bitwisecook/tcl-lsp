puts "FXMARK h_st_sink21"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {global n; incr n; return $n}
proc q {f} {global n; set n 1; set r "$n [ginc] $n"; return $r}
puts [q 1]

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

