# What `namespace forget` removes for simple and qualified patterns.
proc st n {set out {}; foreach c [lsort [info commands ${n}::*]] {lappend out [namespace tail $c]}; puts $out}
proc g1 {} {}; proc g2 {} {}
namespace eval a {namespace export *; foreach p {x1 x2 y1 y2 z1} {proc $p {} {return a}}}
namespace eval b {namespace export *; namespace import ::a::x* ::a::y*}
namespace eval c {proc x9 {} {}; namespace import ::b::*}
proc reset {} {namespace eval c {namespace import -force ::b::*}}
st c
foreach p {x1 x* x9 ::c::x1 ::b::x1 ::a::x1 ::a::y* ::x1 nope ::nosuch::x a::x1 ::b::* ::a::* ::* * :: {} ::a::} {
    reset
    puts "$p [catch {namespace eval c [list namespace forget $p]} m] $m"; st c
}
reset; rename c::x1 c::x3; namespace eval c {namespace forget x1}; st c; namespace eval c {namespace forget x3}; st c
reset; rename a::x1 a::w1; namespace eval c {namespace forget ::a::x1}; st c; namespace eval c {namespace forget ::a::w1}; st c
namespace import a::z1; puts [info commands z1]; namespace forget z1; puts [info commands z1]
namespace import a::z1; namespace forget ::z1; puts [info commands z1]; namespace forget a::z1; puts [info commands z1]
rename puts P
namespace eval a {proc puts args {P $args}}
namespace import a::puts; puts hi; namespace forget puts; rename P puts; puts there
