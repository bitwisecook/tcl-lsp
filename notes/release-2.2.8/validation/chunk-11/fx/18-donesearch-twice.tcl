proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a {x 1}
set s [array startsearch a]
t d1 {array donesearch a $s}
t d2 {array donesearch a $s}
t any {array anymore a $s}
t nx {array nextelement a $s}
set s2 [array startsearch a]
t s2 {set s2}
t s2-old {array donesearch a $s}
