proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a {x 1}
set s [array startsearch a]
t ss0 {array startsearch}
t ss2 {array startsearch a b}
t ne1 {array nextelement a}
t ne3 {array nextelement a $s extra}
t an1 {array anymore a}
t an3 {array anymore a $s extra}
t ds1 {array donesearch a}
t ds3 {array donesearch a $s extra}
t ss-scalar {set sc 1; array startsearch sc}
t ss-missing {array startsearch nosuch}
t ne-missing {array nextelement nosuch s-1-nosuch}
t an-missing {array anymore nosuch s-1-nosuch}
t ds-missing {array donesearch nosuch s-1-nosuch}
t ne-scalar {array nextelement sc s-1-sc}
t prefix-start {array start a}
t prefix-next {array next a $s}
t prefix-any {array any a $s}
t prefix-done {array done a $s}
t prefix-stat {array stat a}
t ambig {array s a}
