proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set g {k1 1 k2 2}
proc viaUpvar {} {
    upvar 1 g al
    set s [array startsearch al]
    set out [list $s [array nextelement al $s]]
    lappend out [catch {array nextelement g $s} r] $r
    return [list $out $s]
}
t up {set res [viaUpvar]}
set sid [lindex $res 1]
t up-global-name {array nextelement g $sid}
t up-alias-name {array nextelement al $sid}
proc viaGlobal {} { global g; return [array startsearch g] }
t gl {set gs [viaGlobal]}
t gl-cont {array nextelement g $gs}
proc cont {id} { global g; list [array nextelement g $id] [array anymore g $id] }
t across {cont $gs}
proc fin {id} { upvar #0 g x; array donesearch x $id }
t fin-alias {fin $gs}
t fin-after {array nextelement g $gs}
proc fin2 {id} { upvar #0 g x; array donesearch g $id }
set gs2 [array startsearch g]
t fin2 {fin2 $gs2}
proc upel {} { upvar 1 g(k1) e; array startsearch e }
t upel {upel}
