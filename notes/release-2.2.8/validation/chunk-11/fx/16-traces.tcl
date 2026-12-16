proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
set log {}
array set a {x 1 y 2}
trace add variable a {read write unset} apply1
proc apply1 {n1 n2 op} { lappend ::log [list $n1 $n2 $op] }
t s {set s [array startsearch a]}
t n {array nextelement a $s}
t rd {set a(x)}
t n2 {array nextelement a $s}
t wr {set a(x) 5}
t n3 {array anymore a $s}
t d {array donesearch a $s}
puts "log=$log"
set log {}
trace remove variable a {read write unset} apply1
proc addOnRead {n1 n2 op} { lappend ::log [list $n2 $op]; if {$n2 eq "x"} { set ::b(added) 1 } }
array set b {x 1 y 2}
trace add variable b read addOnRead
set s [array startsearch b]
t readx {set b(x)}
t after-add {array nextelement b $s}
puts "log=$log"
proc arrTrace {n1 n2 op} { lappend ::log2 [list $n1 $n2 $op] }
set log2 {}
array set c {x 1}
trace add variable c array arrTrace
t c-s {set cs [array startsearch c]}
t c-n {array nextelement c $cs}
t c-a {array anymore c $cs}
t c-d {array donesearch c $cs}
t c-st {array statistics c}
puts "log2=$log2"
proc unsetTrace {n1 n2 op} { lappend ::log3 [list $n1 $n2 $op] }
set log3 {}
array set d {x 1 y 2}
trace add variable d unset unsetTrace
set ds [array startsearch d]
t d-un {unset d(x)}
t d-n {array nextelement d $ds}
t d-unall {unset d}
puts "log3=$log3"
