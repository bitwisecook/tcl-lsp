proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a {x 1 y 2}
set s [array startsearch a]
t un {unset a}
t n1 {array nextelement a $s}
t ex {array exists a}
array set a {x 1}
t n2 {array nextelement a $s}
t any {array anymore a $s}
t d {array donesearch a $s}
t new {array startsearch a}
proc p {} { array set l {a 1 b 2}; set s [array startsearch l]; unset l; set l(c) 3; catch {array nextelement l $s} r; return [list $s $r [array startsearch l]] }
t proc {p}
