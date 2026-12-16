proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a {x 1}
array set b {y 2}
set s [array startsearch a]
t wrong-b {array nextelement b $s}
t wrong-b-anymore {array anymore b $s}
t wrong-b-done {array donesearch b $s}
set sc 5
t scalar {array nextelement sc $s}
t missing {array nextelement nosuch $s}
t right {array nextelement a $s}
t qualified {array nextelement ::a $s}
