proc probe {x} {
    foreach s {
        {expr {$x * 1}} {expr {sin($x)}} {format %f $x} {lsort -real [list $x 1]}
        {lsearch -exact -real [list $x 1] 1} {string length [binary format d $x]}
        {expr {$x < 1}} {expr {!$x}}
    } {
        set ::errorCode NONE
        set rc [catch $s r]
        puts "$x | $s | $rc $r | $::errorCode"
    }
}
foreach v {1e-320 1e-400 1e400} {
    probe $v
    puts "$v | top < | [expr {$v < 1}]"
}
