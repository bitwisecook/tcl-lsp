proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
for {set i 0} {$i < 2000} {incr i} { set a($i) $i }
t st {array statistics a}
for {set i 0} {$i < 1500} {incr i} { unset a($i) }
t st-shrunk {array statistics a}
for {set i 0} {$i < 300} {incr i} { set b(key-$i-[string repeat x [expr {$i % 7}]]) 1 }
t st-b {array statistics b}
