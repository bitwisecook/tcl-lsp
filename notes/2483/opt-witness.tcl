proc p {} {
    set a [catch {format %f 1e400} r1]
    set b [catch {format %e 1e-320} r2]
    set c [catch {lsort -real {1e-400 1}} r3]
    set d [catch {lsearch -exact -real {1e400 1} 1} r4]
    set e [expr {"1e-320" < 1}]
    set f [string is double 1e400]
    return [list $a $r1 $b $r2 $c $r3 $d $r4 $e $f]
}
puts [p]
