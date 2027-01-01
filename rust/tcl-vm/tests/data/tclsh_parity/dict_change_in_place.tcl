# A dictionary changed in place: aliases keep the old value, the order of
# insertion stays, and the hash table grows as in C.
proc filled {n} {
    set d {}
    for {set i 0} {$i < $n} {incr i} {dict set d k$i $i}
    return $d
}
proc show {name value} {puts "$name: $value"}
proc buckets {d} {regexp {table, (\d+) buckets} [dict info $d] -> n; return $n}

proc aliases {} {
    set d [filled 3]
    set copy $d
    dict set d k1 changed
    show alias "$copy | $d"
    set list [list $d $d]
    dict unset d k0
    show inside "$list | $d"
    set nested [dict create a [dict create b 1 c 2] z 0]
    set inner [dict get $nested a]
    dict set nested a b 9
    dict set nested a new x 1
    show nested "$inner | $nested"
    dict unset nested a c
    show nested "$inner | $nested"
}
aliases

proc order {} {
    set d [filled 14]
    foreach k {k3 k0 k13 k7} {dict unset d $k}
    dict set d k3 back
    dict set d k5 same
    show order $d
    foreach k {k3 k0 k5} {show $k [dict exists $d $k]}
    foreach k [dict keys $d] {dict unset d $k}
    show emptied "[dict size $d] <$d>"
}
order

proc history {} {
    set d [filled 40]
    show grown [buckets $d]
    for {set i 5} {$i < 40} {incr i} {dict unset d k$i}
    show shrunk [buckets $d]
    set copy $d
    dict set d k1 x
    show copied "[buckets $copy] [buckets $d]"
}
history

proc spelling {} {
    set d { a  {1  2}   b {x y z} }
    show refused "[catch {dict set d b c d 1} msg] $msg"
    show refused "[catch {dict set d a 1 q r} msg] $msg"
    show refused "[catch {dict unset d a 7 q} msg] $msg"
    show kept <$d>
    show refused "[catch {dict lappend d b \{} msg] $msg"
    show after <$d>
    set bad {a "\{" b}
    show refused "[catch {dict lappend bad a 1} msg] $msg"
    set bad [list a \{ b 1]
    show refused "[catch {dict lappend bad a 1} msg] $msg"
    show kept <$bad>
}
spelling

proc updates {} {
    set d {}
    dict incr d n
    dict incr d n 41
    dict append d s ab cd
    dict append d s
    dict append d empty
    dict lappend d l 1 {2 3}
    dict lappend d l
    dict lappend d none
    show updates $d
    set held [dict get $d l]
    dict lappend d l 4
    dict append d s ef
    show held "$held | $d"
    show refused "[catch {dict incr d s} msg] $msg"
    show kept $d
}
updates

proc bindings {} {
    set d {a 1 b 2 c 3}
    set old $d
    dict with d {set a 10; unset b; set extra 1}
    show with "$old | $d"
    dict update d c see q new {incr see; set new 5}
    show update $d
    dict update d a gone {unset gone}
    show update $d
    set n {x {p 1 q 2} y 0}
    dict with n x {set p 7; unset q}
    show path $n
    dict with n {set y 1; unset n}
    show unset [info exists n]
}
bindings

proc traced {args} {upvar 1 [lindex $args 0] v; lappend ::log [lindex $args 2] $v}
proc watch {} {
    set ::log {}
    set d {a 1}
    trace add variable d write traced
    dict set d b 2
    dict incr d a
    dict lappend d c 3
    dict unset d b
    show traced $::log
}
watch

proc noted {args} {lappend ::log [lindex $args 2]}
proc rewritten {args} {upvar 1 [lindex $args 0] v; set v {z 0}}
proc refused {args} {error no}
proc accesses {} {
    set c dict
    foreach command {dict $c} {
        set ::log {}
        set d {a 1}
        trace add variable d {read write} noted
        eval "$command set d b 2; $command incr d a; $command append d a 1"
        eval "$command lappend d a x; $command unset d b"
        show accesses $::log
        trace remove variable d {read write} noted
    }
    trace add variable d write rewritten
    show rewritten "[dict set d a 3] | $d"
    trace remove variable d write rewritten
    trace add variable d read refused
    show unread "[catch {dict set d q 1} msg] $msg"
    trace remove variable d read refused
    show unread $d
    trace add variable d write refused
    show unwritten "[catch {dict set d w 1} msg] $msg"
    trace remove variable d write refused
    show unwritten $d
}
accesses

set g {a 1}
set arr(d) {a 1}
dict set g b 2
dict set arr(d) b 2
dict lappend arr(d) l x y
show global "$g | $arr(d)"
namespace eval ns {variable v {q 1}; dict set v r 2; dict unset v q}
show namespace $ns::v

proc keys {} {
    set d {}
    foreach k [list 1 1.0 01 "" " " \x00 \u00e9 {a b} "\{"] {dict set d $k [string length $k]}
    foreach k [list 1 1.0 01 "" " " \x00 \u00e9 {a b} "\{" absent] {puts -nonewline "[dict exists $d $k] "}
    puts [dict size $d]
    set k [list a b]
    dict set d $k 1
    lappend k c
    show key "[dict exists $d {a b}] [dict exists $d {a b c}]"
}
keys

proc mapped {} {
    show map [dict map {k v} {a 1 b 2 c 3} {if {$k eq "c"} {set k a}; incr v}]
    show filter [dict filter {a 1 b 2 c 3} script {k v} {expr {$v != 2}}]
    show remove [dict remove {a 1 b 2 c 3 a 4} b zz]
    show getdef [catch {dict getdef {a {b 1}} a c none} r]$r
}
mapped
