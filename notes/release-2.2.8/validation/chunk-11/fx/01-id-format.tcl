proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a {x 1 y 2}
array set b {z 3}
t s1 {set s1 [array startsearch a]}
t s2 {set s2 [array startsearch a]}
t s3 {set s3 [array startsearch b]}
t d1 {array donesearch a $s1}
t s4 {set s4 [array startsearch a]}
t d2 {array donesearch a $s2}
t d4 {array donesearch a $s4}
t s5 {set s5 [array startsearch a]}
t reuse-old {array nextelement a $s1}
unset a
array set a {q 1}
t s6-after-recreate {array startsearch a}
t s3-still {array nextelement b $s3}
