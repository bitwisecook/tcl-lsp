# Error traces of `subst`, whose template may not parse.
foreach s {
 {subst {[append ::log a; append ::log "b]}}
 {subst {[append ::log "b]}}
 {subst {x[append ::log a}}
 {subst {a(x $a(}}
 {subst {[append ::log a][append ::log c; append ::log [b}}
 {subst {[error e; append ::log "b]}}
 {subst {[error e]}}
 {subst {[append ::log a; error e]}}
 {subst {$undef}}
 {subst {$undef [append x "b]}}
 {subst {[append x a
  append x "b]}}
 {set x [subst {[append x a; append x "b]}]}
 {subst -nocommands {[append x a; append x "b]$undef}}
 {set t {[append x a; append x "b]}; subst $t}
 {set t {$a(}; subst $t}
 {subst {${a b c}}}
 {subst {[append x "b" c "d"e]}}
 {subst {[append x a; append x "d"e]}}
} {
 set ::log {}
 puts "[catch {uplevel #0 $s} m] <$m> <$errorInfo> $::log"
 puts --
 set ::log {}
 proc q {} $s
 puts "[catch {q} m] <$m> <$errorInfo>"
 puts --
 puts "[catch $s m] <$m> <$errorInfo>"
 puts --
}
foreach s {
 {subst <$a([error e])>}
 {subst <$a([append x a; append x "b])>}
 {subst <$a([append x "b])>}
 {subst <$a($undef)>}
 {subst <$a([append x>}
 {subst <x[append ::log "b>}
 {subst <x[append ::log <b]c>}
 {subst <x[append ::log a; append ::log b
  append ::log c>}
 {subst <x[append ::log a; append ::log b;
  >}
 {subst <x[>}
 {subst <x[append ::log a; append ::log "b
 c] d>}
 {subst <x[append ::log a; append ::log "b"c; append ::log d] d>}
 {subst <[set ::log [append ::log a; append ::log "b"c]]>}
} {
 set s [string map {< \x7b > \x7d} $s]
 set ::log {}
 puts "[catch {uplevel #0 $s} m] <$m> <$errorInfo> $::log"
 puts --
}
