proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a {x 1}
t unk {array nextelement a s-9-a}
t unk-any {array anymore a s-9-a}
t unk-done {array donesearch a s-9-a}
t bad1 {array nextelement a foo}
t bad2 {array nextelement a s-x-a}
t bad3 {array nextelement a s-1-}
t bad4 {array nextelement a s-1}
t bad5 {array nextelement a {}}
t bad6 {array anymore a s--1-a}
t bad7 {array donesearch a s-01-a}
set s [array startsearch a]
t s {set s}
t lead0 {array nextelement a s-01-a}
t plus {array nextelement a s-+1-a}
t good {array nextelement a s-1-a}
