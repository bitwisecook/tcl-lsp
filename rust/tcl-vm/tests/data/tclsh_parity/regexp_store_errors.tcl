proc t {label script} {
    set code [catch {uplevel #0 $script} m]
    puts "$label: $code [list $m] [list [expr {$code ? $::errorCode : ""}]]"
}
array set m {}
set s 1
t issue {regexp {(a)} a m}
t capture-array {regexp {(a)} a whole m}
t elem-of-scalar {regexp {(a)} a s(k)}
t indices-array {regexp -indices {(a)} a m}
t nomatch-array {regexp {(b)} a m}
t match-ok {list [regexp {(a)} a w c] $w $c}
t nomatch-sub {list [regexp {(a)|(b)} b w x y] $w $x $y}
proc tr args {error STOP}
set tv 0
trace add variable tv write tr
t trace-store {regexp a a tv}
t regsub-array {regsub a a b m}
t regsub-elem-scalar {regsub a a b s(k)}
