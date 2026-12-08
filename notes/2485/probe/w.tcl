foreach s {
    {expr {-9223372036854775808}}
    {expr {-9223372036854775807-1}}
    {expr {wide(-9223372036854775807-1)}}
    {format %d [expr {-9223372036854775807-1}]}
    {format %ld [expr {-9223372036854775807-1}]}
    {format %lld [expr {-9223372036854775807-1}]}
    {format %i [expr {-9223372036854775807-1}]}
    {format %05d [expr {-9223372036854775807-1}]}
    {format %.3d [expr {-9223372036854775807-1}]}
    {format %x [expr {-9223372036854775807-1}]}
    {format %s [expr {-9223372036854775807-1}]}
    {set y [expr {-9223372036854775807-1}]; string length $y}
    {list [expr {-9223372036854775807-1}]}
    {expr {-9223372036854775807-1 == -9223372036854775807-1}}
    {incr ::z 0}
    {expr {-9223372036854775807 - 2}}
    {expr {-9223372036854775807}}
} { set ::z [expr {-9223372036854775807-1}]; set ::errorCode NONE; set rc [catch $s r]; puts "$s -> $rc <$r> $::errorCode" }
proc p {} { set a [expr {-9223372036854775807-1}]; return "$a [expr {$a + 0}] [format %d $a]" }
puts [p]
