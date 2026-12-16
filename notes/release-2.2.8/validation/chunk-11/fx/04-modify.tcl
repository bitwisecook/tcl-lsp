proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
array set a {x 1 y 2 z 3}
set s [array startsearch a]
t n1 {array nextelement a $s}
t setexisting {set a(x) 10}
t n2 {array nextelement a $s}
t add {set a(new) 4}
t n3 {array nextelement a $s}
t any3 {array anymore a $s}
t done3 {array donesearch a $s}
set s [array startsearch a]
t rm {unset a(y)}
t n4 {array nextelement a $s}
set s [array startsearch a]
t setsame {array set a {x 99}}
t n5 {array nextelement a $s}
t setnew {array set a {brandnew 1}}
t n6 {array nextelement a $s}
set s [array startsearch a]
t incrnew {incr a(cnt)}
t n7 {array nextelement a $s}
set s [array startsearch a]
t appendex {append a(x) z}
t n8 {array nextelement a $s}
set s [array startsearch a]
t lappendnew {lappend a(lst) z}
t n9 {array anymore a $s}
