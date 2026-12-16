proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
set sc 1
t scalar {array statistics sc}
t missing {array statistics nosuch}
t arity0 {array statistics}
t arity2 {array statistics a b}
array set a {x 1}
upvar 0 a al
t alias {array statistics al}
proc p {} { array set l {q 1 r 2}; array statistics l }
t local {p}
t elem {array statistics a(x)}
