proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set e {}
t ex {array exists e}
t s {set s [array startsearch e]}
t any {array anymore e $s}
t next {array nextelement e $s}
t next2 {array nextelement e $s}
t any2 {array anymore e $s}
t done {array donesearch e $s}
array set f {only 1}
set s [array startsearch f]
t f-any {array anymore f $s}
t f-n {array nextelement f $s}
t f-any2 {array anymore f $s}
t f-n2 {array nextelement f $s}
t f-n3 {array nextelement f $s}
