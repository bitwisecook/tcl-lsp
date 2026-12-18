proc app {l v} {return [concat $l [list $v]]}
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {set ys [app $ys $i]}
}
puts [llength $ys]
