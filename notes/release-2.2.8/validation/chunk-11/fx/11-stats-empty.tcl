proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set e {}
t st {array statistics e}
array set e {x 1}
unset e(x)
t st-after-rm {array statistics e}
