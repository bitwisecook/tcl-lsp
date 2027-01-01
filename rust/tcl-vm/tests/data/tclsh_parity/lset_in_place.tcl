# lset changes an unshared list in place; every other holder keeps its value.
proc show {label args} { puts "$label: [join [lmapish $args] { | }]" }
proc lmapish l { set r {}; foreach e $l { lappend r <$e> }; return $r }
proc try1 {label script} {
    set code [catch {uplevel 1 $script} msg]
    puts "$label: $code <$msg>"
}
proc fresh {} { return [list a b [list c d [list e f]] g] }

proc aliases {} {
    set x [fresh]; set y $x
    lset x 0 A
    show alias $x $y
    set x [fresh]; set inner [lindex $x 2]
    lset x 2 1 D
    show inner $x $inner
    set deep [lindex $x 2 2]
    lset x 2 2 0 E
    show deep $x $inner $deep
    set copy $x; set innercopy [lindex $copy 2]
    lset x {2 2 1} F
    show both $x $copy $innercopy
}
aliases

proc twice {} {
    set e [list p q]; set x [list $e $e $e]
    lset x 1 0 P
    show twice $x $e
    lset x 2 [lindex $x 1]
    lset x 1 1 Q
    show moved $x $e
}
twice

proc itself {} {
    set x [fresh]
    lset x 0 $x
    show self $x
    lset x 0 2 $x
    show selfdeep $x
    set x [fresh]
    lset x 2 2 [lindex $x 2]
    show innerself $x
    lset x $x
    show whole $x
    lset x {} $x
    show wholeempty $x
}
itself

proc texts {} {
    set x "a  {b c}\td"
    set y $x
    lset x 1 0 B
    show text $x $y
    set z "a b c"; string length $z; lset z 1 {x y}
    show length $z [string length $z] [llength $z]
    set n [list 1 2 3]; lset n 1 [expr {4+5}]
    show number $n [expr [join $n +]]
    set d [list k v k2 v2]; lset d 1 w
    show after $d [lindex $d 1] [lsort $d] [lrange $d 0 1]
    append d " tail"; lset d 0 K
    show appended $d
    set s abc; lset s 0 {x y}
    show scalar $s [llength $s]
    set e [list "#a" b]; lset e 1 "#c"; show hash $e
    lset e 0 {}; show empty $e
}
texts

proc failing {} {
    set x [fresh]
    string length $x
    try1 range {lset x 9 z}
    try1 negative {lset x -1 z}
    try1 innerrange {lset x 2 9 z}
    try1 badindex {lset x 2 bogus z}
    try1 end {lset x end-1 end end z}
    try1 atom {lset x 0 0 z}
    try1 atomdeep {lset x 0 0 0 zz}
    show kept $x
    set bad "a \{b"
    try1 unbalanced {lset bad 0 z}
    show bad $bad
    set half [list a "b \{c" d]
    try1 half {lset half 1 0 z}
    show half $half
    try1 missing {lset nosuch 0 z}
    try1 emptylist {set e {}; lset e 0 z}
    try1 emptyend {set e {}; lset e end z}
}
failing

proc traced {} {
    set x [fresh]
    set seen {}
    trace add variable x write {lappend seen W ;#}
    lset x 0 A
    lset x 2 2 0 E
    show traced $seen $x
    trace remove variable x write {lappend seen W ;#}
    proc change {name args} { upvar 1 $name v; set v [list replaced $v] }
    trace add variable x write change
    set r [lset x 0 B]
    show changed $r $x
}
traced

proc refused {name args} { return -code error refused }
proc blocked {} {
    set x [fresh]; trace add variable x write refused
    try1 blocked {lset x 0 A}
    show blocked $x
}
blocked

proc byname {name} { upvar 1 $name v; lset v 0 U; return $v }
proc places {} {
    global G A
    set G [fresh]; set A(k) $G; set keep $G
    lset G 0 G; lset A(k) 1 A; lset ::G 1 H
    show places $G $A(k) $keep
    set r [byname G]; lset G 3 last
    show upvar $r $G
    set l [fresh]; set r [byname l]; lset l 3 last
    show uplocal $r $l
    set r [lset l 0 one]; lset l 0 two
    show result $r $l
    set i 1; lset l $i [lset l 2 0 [incr i]]
    show nested $l
}
places
places

proc literal {} { set x {a b c}; lset x 0 z; return $x }
show literal [literal] [literal]
proc arg {x} { lset x 0 z; return $x }
set given [fresh]; show arg [arg $given] $given
set l [fresh]; foreach e $l { lset l 0 $e; lset l end $e }
show loop $l
namespace eval ns { variable v [list 1 2]; lset v 0 x; lset ::ns::v 1 y }
show ns $ns::v
set l {}; for {set i 0} {$i < 50} {incr i} { lappend l $i }
for {set i 0} {$i < 50} {incr i} { lset l $i [expr {49 - [lindex $l $i]}] }
show many $l
interp alias {} ls {} lset
ls l 0 alias; eval {lset l 1 eval}; set cmd lset; $cmd l 2 computed
show invoked [lrange $l 0 4]
if {[info tclversion] >= 8.5} {
    set d [dict create k v k2 [dict create a b]]; set keep $d
    set dd [dict get $d k2]
    lset d 1 V; show dict $d [dict get $d k] $keep
    lset d 3 1 B; show dictdeep $d [dict get $d k2 a] $dd [dict get $keep k2 a]
    dict set d k3 v3; lset d 0 K; show dictset $d
    dict lappend d k3 x; lset d end 1 y; show dictlappend $d [dict get $d k3]
}
if {[info tclversion] >= 8.6} {
    set e {}; lset e 0 z; lset e end+1 y; lset e 2 x; show grow $e
    set e [list a [list]]; lset e 1 0 [list]; lset e 1 end+1 q; show growdeep $e
}
if {[info tclversion] >= 9.0} {
    proc newer {} {
        set s [lseq 5]; set t $s; lset s 1 x; show lseq $s $t
        set l [list a b c]; set keep $l; ledit l 0 0 X; lset l 1 Y; show ledit $l $keep
    }
    newer
}
set l [list a b c]; set r [split "x,y,z" ,]; set keep $r
lset r 1 [lset l 2 $r]; show split $r $l $keep
set n [list [list 1 2] [list 3 4]]; foreach row $n { lappend rows $row }
lset rows 0 0 9; lset n 1 1 8; show rows $rows $n
proc back {l} { lset l 0 [lindex $l 1]; return $l }
set s [list a b]; set s [back $s]; set s [back [list $s $s]]; lset s 0 0 c; show back $s
