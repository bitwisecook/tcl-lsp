proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a {x 1}
array set ab {y 1}
set sa [array startsearch a]
set sab [array startsearch ab]
t cross1 {array nextelement a $sab}
t cross2 {array nextelement ab $sa}
array set {a-b} {z 1}
t dash {set sd [array startsearch a-b]}
t dash-n {array nextelement a-b $sd}
t dash-wrong {array nextelement a $sd}
array set {s-1-a} {w 1}
t weird {set sw [array startsearch s-1-a]}
t weird-n {array nextelement s-1-a $sw}
