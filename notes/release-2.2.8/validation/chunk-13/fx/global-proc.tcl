# Computed names that resolve to globals, namespace vars and upvar aliases.
set g 40
namespace eval ::ns {variable v 40; variable arr; array set arr {k 40}}
proc viaglobal {} {global g; set nm g; return [incr $nm]}
proc viaqual {} {set nm ::g; return [incr $nm 2]}
proc viansq {} {set nm ::ns::v; return [incr $nm]}
proc viansarr {} {set nm ::ns::arr(k); return [incr $nm -1]}
proc viansnew {} {set nm ::ns::arr(new); return [incr $nm 7]}
proc viaupvar {} {upvar 1 caller y; set nm y; return [incr $nm 3]}
proc caller {} {set caller 10; set r [viaupvar]; list $r $caller}
proc viaupvarname {v} {upvar 1 $v y; set nm y; set x [incr $nm]; return $x}
proc caller2 {} {set q 1; list [viaupvarname q] $q}
proc caller3 {} {array set arr {e 5}; list [viaupvarname arr(e)] $arr(e)}
proc caller4 {} {list [viaupvarname arr(nope)] [info exists arr(nope)]}
namespace eval ::ns {
    proc viavariable {} {variable v; set nm v; return [incr $nm 100]}
    proc relative {} {set nm v; return [catch {incr $nm} r]}
    proc nsrel {} {set nm ns::v; return [incr ::$nm]}
}
proc globalel {} {global garr; set nm garr; return [incr ${nm}(x)]}
proc wide {} {set nm ::g; return [incr $nm 3000000000]}
foreach call {
    viaglobal viaqual viansq viansarr viansnew caller caller2 caller3 caller4
    ::ns::viavariable ::ns::relative ::ns::nsrel globalel wide
} {
    set status [catch $call result]
    puts [list $call $status $result]
}
puts [list g $g v $::ns::v arr [lsort [array get ::ns::arr]] garr [array get garr]]
