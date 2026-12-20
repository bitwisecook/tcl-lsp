proc row {label body} {
    set status [catch {uplevel 1 $body} result]
    set code {}
    if {$status} {set code $::errorCode}
    puts [list $label $status $result $code]
}
upvar #0 a(k) x
row undefined-alias-set {array default set x fallback}
row undefined-alias-default {list [array exists x] [array default get x]}
row parent-array-size {array size a}
row published-scalar-write {set a(k) defined}
array set b {k defined}
upvar #0 b(k) y
row defined-alias-set {array default set y fallback}
row defined-alias-state {list [array exists y] [array size b] [set b(k)]}
