proc p {} {set a [expr {-9223372036854775807-1}]; return "$a [expr {$a + 0}] [format %d $a]"}
set n [expr {-9223372036854775807-1}]
set out [list [expr {-9223372036854775807-1}] [expr {-9223372036854775808}] \
    [expr {wide(-9223372036854775807-1)}] [expr {~9223372036854775807}] \
    [format "%d %i %05d %.3d %+d|%x %X %o %u" $n $n $n $n $n $n $n $n $n] \
    [catch {format %ld $n} r]$r [catch {format "%lld %llx" $n $n} r]$r \
    [list $n [expr {$n + 0}] [expr {$n == -8}] [string equal $n -8]] \
    [expr {9223372036854775808}] [expr {18446744073709551615}] \
    [catch {expr {18446744073709551616}} r]$r [p]]
puts [join $out \n]
