# Computed array-element names inside procs.
proc elem {name} {set a(k) 40; return [incr ${name}(k)]}
proc elem2 {name amt} {set a(k) 40; return [incr ${name}(k) $amt]}
proc key {k} {set a(k) 40; return [incr a($k)]}
proc key2 {k} {set a(k) 40; return [incr a($k) -1000]}
proc whole {ref} {set a(k) 40; return [incr $ref]}
proc whole2 {ref} {set a(k) 40; set x [incr $ref 3000000000]; list $x $a(k)}
proc missing {name} {set a(k) 40; return [list [incr ${name}(new)] [lsort [array names a]]]}
proc missing2 {ref} {set a(k) 40; set x [incr $ref 5]; list $x [lsort [array names a]]}
proc newarr {name} {return [list [incr ${name}(z)] [array exists $name]]}
proc bareel {name} {set a(k) 40; incr ${name}(k) 3; set a(k)}
proc setel {name} {set a(k) 40; set x [incr ${name}(k)]; list $x $a(k)}
proc spacekey {ref} {set {a(x y)} 1; return [incr $ref]}
foreach call {
    {elem a} {elem2 a 5} {elem2 a -9} {key k} {key2 k} {whole a(k)} {whole2 a(k)}
    {missing a} {missing2 a(q)} {newarr b} {bareel a} {setel a} {spacekey {a(x y)}}
} {
    set status [catch $call result]
    puts [list $call $status $result]
}
