# Variables of the caller and of the global frame in a procedure's first call.
proc bump name {upvar 1 $name value; incr value}
proc both {left right} {
    upvar 1 $left a $right b
    set kept $a
    set a $b
    set b $kept
}
proc drop name {upvar 1 $name value; unset value}
proc link {} {upvar #0 total sum; incr sum 10}

set n 5
bump n
puts [list top $n]
set x 1
set y 2
both x y
puts [list swapped $x $y]
drop x
puts [list exists [info exists x] $y]

set total 1
link
puts [list linked $total]
proc add {} {global total; incr total; set ::total2 [expr {$total * 2}]}
add
puts [list global $total $total2]

# In a loop and a branch of the file itself.
for {set i 0} {$i < 6} {incr i} {
    bump i
    if {$i > 3} {both i n}
}
puts [list loop $i $n]
set items {}
foreach item {a b c} {
    lappend items $item
    drop item
    lappend items [info exists item]
}
puts [list items $items]

# A local whose name the first call of another procedure sets.
proc outer {} {
    set local 1
    bump local
    set result $local
    both local result
    return [list $local $result]
}
puts [list outer [outer] [outer]]
proc creates {} {upvar 1 fresh value; set value made}
proc reader {} {
    set before [info exists fresh]
    creates
    return [list $before $fresh]
}
puts [list created [reader]]
creates
puts [list created_at_top $fresh]

# Scripts run in the caller's frame.
proc with {name value body} {
    upvar 1 $name variable
    set variable $value
    uplevel 1 $body
}
set seen {}
with w 7 {lappend seen $w [info level]}
proc inside {} {with w 8 {list $w [info level]}}
puts [list with $seen [inside]]

# An array element, and a name that is a link already.
set table(k) 1
bump table(k)
proc nested name {upvar 1 $name inner; bump inner; return $inner}
puts [list element [nested table(k)] $table(k)]

# Defaults and the rest list.
proc shape {a {b two} args} {list $a $b $args [info level 0]}
puts [shape 1]
puts [shape 1 2 3 4]
puts [list [catch {shape} message] $message]
puts [list [info args shape] [info body shape] [info default shape b d] $d]
