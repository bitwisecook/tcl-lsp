# Computed scalar names in value and statement position inside procs.
proc ret1 {name} {set n 40; return [incr $name]}
proc ret2 {name amt} {set n 40; return [incr $name $amt]}
proc retlit {name} {set n 40; return [incr $name -3]}
proc retwide {name} {set n 40; return [incr $name 3000000000]}
proc retbig {name} {set n 40; return [incr $name 1000]}
proc setx {name} {set n 40; set x [incr $name]; list $x $n}
proc setx2 {name amt} {set n 40; set x [incr $name $amt]; list $x $n}
proc bare {name} {set n 40; incr $name; set n}
proc bare2 {name amt} {set n 40; incr $name $amt; set n}
proc quoted {name} {set n 40; return [incr "$name"]}
proc cmdname {} {set n 40; return [incr [string range xn 1 end]]}
proc counted {} {
    set n 40
    set ::calls {}
    return [list [incr [nm] [amt]] $::calls $n]
}
proc nm {} {lappend ::calls name; return n}
proc amt {} {lappend ::calls amount; return 2}
proc neg {name} {set n 5; return [incr $name -128]}
proc neg2 {name} {set n 5; return [incr $name -129]}
proc pos {name} {set n 5; return [incr $name 127]}
proc pos2 {name} {set n 5; return [incr $name 128]}
proc wideval {name} {set n 2147483647; return [incr $name]}
proc wideval2 {name} {set n 9223372036854775807; return [incr $name -1]}
foreach call {
    {ret1 n} {ret2 n 2} {ret2 n -7} {ret2 n 3000000000} {retlit n} {retwide n} {retbig n}
    {setx n} {setx2 n 5} {setx2 n -100000} {bare n} {bare2 n 9} {quoted n} {cmdname} {counted}
    {neg n} {neg2 n} {pos n} {pos2 n} {wideval n} {wideval2 n}
} {
    set status [catch $call result]
    puts [list $call $status $result]
}
