proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
proc loc {} { array set l {a 1}; return [array startsearch l] }
t loc1 {loc}
t loc2 {loc}
namespace eval gone { variable arr; array set arr {a 1 b 2} }
set s [array startsearch ::gone::arr]
t nsdel {namespace delete gone}
t after-nsdel {array nextelement ::gone::arr $s}
array set g {a 1 b 2}
proc killalias {} { upvar 1 g al; unset al }
set s [array startsearch g]
t unset-via-alias {killalias}
t after-alias {array nextelement g $s}
array set h {a 1 b 2}
set s [array startsearch h]
proc addvia {} { upvar 1 h al; set al(new) 1 }
t add-via-alias {addvia}
t after-add {array nextelement h $s}
array set k {a 1}
set s [array startsearch k]
t rename-elem {set k(a) [array get k]}
t after-rewrite {array nextelement k $s}
t many {set ids {}; for {set i 0} {$i < 25} {incr i} {lappend ids [array startsearch k]}; lindex $ids end}
t many-done {foreach id $ids {array donesearch k $id}; array startsearch k}
