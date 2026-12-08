proc show {script} {
    set ::errorCode NONE
    set code [catch {uplevel #0 $script} result]
    puts "$code <$result> <$::errorCode>"
}
array set arr {k 1}
show {array set arr(k) {a 1}}
show {array set {my x(k)} {a 1}}
show {array set (x) {a 1}}
show {set n s(k); array set $n {}}
show {lset nosuch 0 1}
show {proc pp {} {lset nosuch 0 1}; pp}
show {append nosuch}
show {proc pp {} {append nosuch}; pp}
show {dict with nosuch {}}
show {proc pp {} {dict with nosuch {}}; pp}
show {dict update nosuch k v {}}
show {proc pp {} {dict update nosuch k v {}}; pp}
show {proc pp {} {set x [subst {$nosuch}]}; pp}
show {subst {$nosuch}}
show {subst {$arr(z)}}
show {subst {$arr}}
show {expr {$arr(z)}}
show {proc pp {} {array set q {}; expr {$q}}; pp}
show {set s 1; set q(k)}
show {info tclversion; unset tcl_version; info tclversion}
