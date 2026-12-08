proc row {name body} {
    set ::errorCode NONE
    set rc [catch {uplevel #0 $body} r]
    puts [list $name $rc $r $::errorCode]
}
proc prow {name args body} {
    proc p_$name $args $body
    set ::errorCode NONE
    set rc [catch {p_$name} r]
    puts [list proc:$name $rc $r $::errorCode]
}
row sii {string is integer 4294967296}
prow sii {} {string is integer 4294967296}
prow add {} {expr {0.1 + 0.2}}
prow div {{x 1}} {expr {$x / 3.0}}
prow mul {{x 3}} {expr {$x * 1.1}}
row incr1 {set x 1; catch {unset n}; incr n $x}
prow incr1 {{x 1}} {incr n $x}
prow incr2 {} {incr n}
prow incr3 {{x 1}} {incr n $x; set n}
row incr4 {catch {unset n}; incr n abc}
prow incr4 {} {incr n abc}
row lrep {lreplace {a b c} 5 6 x}
prow lrep {} {lreplace {a b c} 5 6 x}
prow lrepv {{l {a b c}} {i 5}} {lreplace $l $i 6 x}
row lidx {set l {a b c}; lindex $l 1+1}
prow lidx {{l {a b c}}} {lindex $l 1+1}
prow dz {{x 0}} {expr {1.0 / $x}}
prow int {{x 1e20}} {expr {int($x)}}
prow shl {{x 64}} {expr {1 << $x}}
prow fmtc {} {string length [format %c 128512]}
