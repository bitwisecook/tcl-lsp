# Computed name equal to a local's name, and literal-name controls.
proc alias {} {set n 40; set name n; set r [incr $name]; list $r $n [info locals n]}
proc self {} {set name 5; set r [catch {incr $name} msg]; list $r $msg [info exists 5] [set 5]}
proc selfname {} {set name name; return [catch {incr $name} msg]}
proc argalias {n} {set n 40; set name n; return [list [incr $name] $n]}
proc arralias {} {set a(k) 40; set name a; set x [incr ${name}(k)]; list $x $a(k)}
proc litscalar {} {set n 40; return [incr n]}
proc litscalar2 {} {set n 40; return [incr n 5]}
proc litscalar3 {} {set n 40; set x [incr n 300]; list $x $n}
proc litarray {} {set a(k) 40; return [incr a(k)]}
proc litarray2 {} {set a(k) 40; return [incr a(k) -2]}
proc litbraced {} {set n 40; return [incr {n}]}
proc litbare {} {set n 40; incr n; set n}
proc litbraceddollar {} {set {$n} 40; return [incr {$n}]}
proc litescaped {} {set {a b} 40; return [incr a\ b]}
proc mixed {} {set n 1; set m 10; set nm m; list [incr n] [incr $nm] [incr n] $n $m}
foreach call {alias self selfname argalias arralias litscalar litscalar2 litscalar3 litarray litarray2 litbraced litbare litbraceddollar litescaped mixed} {
    set status [catch $call result]
    puts [list $call $status $result]
}
