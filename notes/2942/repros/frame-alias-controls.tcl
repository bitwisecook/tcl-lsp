proc p {} {set _ [upvar #0 g local]; set local 1}
proc s {} {uplevel #0 {::upvar 0 g local; ::set local 1}}
proc deep {} {uplevel 3 {::set x 2}}
proc w2 {} {deep}
proc w1 {} {w2}
proc outer {} {set x 1; w1; return $x}
set g 0
p
puts [list embedded $g]
set g 0
s
puts [list same-frame $g]
puts [list wrapper-distance [outer]]

proc paired {} {
    set first 1
    set second 2
    set source second
    set alias right
    upvar 0 first left $source $alias
    set left 3
    set right 4
    return [list $first $second]
}
puts [list computed [paired]]
