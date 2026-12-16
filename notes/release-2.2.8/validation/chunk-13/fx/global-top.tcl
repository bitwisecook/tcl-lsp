# Top-level computed names resolving to namespace vars.
namespace eval ::ns {variable v 40; variable arr; array set arr {k 40}}
set nm ::ns::v
puts [list qual [incr $nm] $::ns::v]
set nm ::ns::arr(k)
set x [incr $nm 3]; puts [list qualel $x $::ns::arr(k)]
set nm ::ns::arr(fresh)
puts [list qualnew [catch {incr $nm} r] $r]
upvar 0 ::ns::v alias
set nm alias
puts [list upvar0 [incr $nm 2] $::ns::v]
namespace eval ::ns {
    set nm v
    puts [list inns [incr $nm] $v]
    puts [list inns2 [incr [string trim " v "]] $v]
}
