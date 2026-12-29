# #2485: 8.4/8.5 print the most negative wide integer as `-8`; both engines print `-9223372036854775808`
foreach s {
    {expr {-9223372036854775808}}
    {expr {-9223372036854775807-1}}
    {expr {wide(-9223372036854775807-1)}}
    {format %d [expr {-9223372036854775807-1}]}
} { catch $s r; puts "<$r>" }
