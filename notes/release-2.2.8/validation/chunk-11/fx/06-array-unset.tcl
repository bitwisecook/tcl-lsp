proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a {x 1 y 2 z 3}
set s [array startsearch a]
t aup {array unset a y}
t n1 {array nextelement a $s}
set s [array startsearch a]
t aupnomatch {array unset a nomatch*}
t n2 {array nextelement a $s}
set s [array startsearch a]
t auall {array unset a}
t n3 {array nextelement a $s}
t ex {info exists a}
array set a {p 1}
set s [array startsearch a]
t aupall {array unset a *}
t n4 {array nextelement a $s}
t ex2 {list [info exists a] [array exists a] [array size a]}
t s-after {array startsearch a}
