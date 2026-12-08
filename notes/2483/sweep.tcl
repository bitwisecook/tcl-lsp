set scripts {
    {expr {-$x}} {expr {!$x}} {expr {$x ? 1 : 0}} {expr {abs($x)}} {expr {int($x)}} {expr {double($x)}}
    {expr {round($x)}} {expr {wide($x)}} {expr {sqrt($x)}} {expr {pow($x,1)}} {expr {fmod($x,1)}}
    {expr {hypot($x,1)}} {expr {atan2($x,1)}} {expr {ceil($x)}} {expr {floor($x)}} {expr {exp($x)}}
    {expr {log($x)}} {expr {$x + 1}} {expr {$x / 2}} {expr {$x eq "1e400"}} {expr {$x != 1}}
    {expr {$x > 0}} {expr {$x <= 0}} {expr {$x}} {expr {$x ** 1}} {set y $x; incr y}
    {string is double $x} {string is integer $x} {format %s $x} {format %d $x} {format %x $x}
    {format %.3g $x} {format %5.1f $x} {lsort -integer [list $x 1]} {lsort -dictionary [list $x 1]}
    {lsort [list $x 1]} {lsearch -exact [list $x 1] $x} {lsearch -sorted -real [list 0 1] $x}
    {binary format d $x} {binary format f $x} {expr {max($x,1)}} {expr {min($x,1)}} {expr {bool($x)}}
    {if {$x} {set r t} else {set r f}} {while {$x} {break}; set r w} {expr {$x in {1}}}
    {expr {"$x" < "2"}} {string compare $x 1} {expr {entier($x)}} {expr {isqrt($x)}}
    {lsort -real -unique [list $x $x]} {lsort -real -index 0 [list [list $x] {1}]}
}
foreach v {1e-320 1e-400 1e400 -1e400 1e300 0.5 abc} {
    set x $v
    foreach s $scripts {
        set ::errorCode NONE
        set rc [catch $s r]
        puts "$v | $s | $rc <$r> $::errorCode"
    }
}
proc p {x} {
    foreach s {{expr {-$x}} {expr {!$x}} {expr {$x + 1}} {expr {abs($x)}} {expr {double($x)}} {expr {$x < 1}} {expr {$x == $x}} {format %g $x} {expr {$x ? 1 : 0}} {expr {int($x)}} {expr {wide($x)}} {expr {round($x)}}} {
        set ::errorCode NONE
        set rc [catch $s r]
        puts "p $x | $s | $rc <$r> $::errorCode"
    }
}
foreach v {1e-320 1e-400 1e400 0.5} {p $v}
