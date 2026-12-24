# Element names whose parentheses or keys are escaped, built at run time.
set n 0
proc t {body} {
  global n
  proc p$n {} $body
  puts "$n: [catch p$n r]:$r"
  incr n
}
t {set k K; set a(K) 1; unset a\($k); array names a}
t {set k K; set a(K) 1; set x [unset a\($k)]; array names a}
t {set k K; set a(K) 1; unset a($k\)); array names a}
t {set k K; set {a(K))} 1; unset a($k\)); array names a}
t {set k K; set a(K]) 1; unset a($k\]); array names a}
t {set k K; set a(K]) 1; set x [unset a($k\])]; array names a}
t {set k K; set a(\$K) 1; unset a(\$$k); array names a}
t {set k K; set a(K) 1; unset a(\x4b); array names a}
t {set k K; set a(K) 1; unset "a(\x4b)"; array names a}
t {set k K; set "a(K b)" 1; unset "a($k b)"; array names a}
t {set k K; set "a(K b)" 1; unset a($k\ b); array names a}
t {set k K; set "a(K b)" 1; set x [unset a($k\ b)]; array names a}
t {set k K; set {a($k)} 1; unset {a($k)}; array names a}
t {set k K; set {a($k)} 1; set x [unset {a($k)}]; array names a}
t {set k K; set a(K) 1; unset \x61($k); array names a}
t {set k K; set a(K) 1; unset -nocomplain a\($k); array names a}
t {set k K; set a(K) 1; unset a\($k\); array names a}
t {set k K; set a(K) 1; set b(K) 1; unset a\($k) b(\x4b); list [array names a] [array names b]}
t {set k K; set a(K) 1; set m a; unset ${m}\($k); array names a}
t {set k K; set a(K) 1; set m a; unset ${m}($k); array names a}
t {set k K; set a(K) 1; unset a([set k]); array names a}
t {set k K; set a(K) 1; unset a\([set k]); array names a}
t {set k K; set a(K) 1; incr a\($k); set a(K)}
t {set k K; set a(K) 1; set x [incr a\($k)]; set a(K)}
t {set k K; set a(K) 1; append a\($k) z; set a(K)}
t {set k K; set a(K) 1; set x [append a\($k) z]; set a(K)}
t {set k K; set a(K) 1; lappend a\($k) z; set a(K)}
t {set k K; set a\($k) 1; array names a}
t {set k K; set a(K) 1; info exists a\($k)}
t {set k K; set a(K) 1; array exists a\($k)}
t {set k K; set "a(K b)" 1; incr a($k\ b); set a(K\ b)}
t {set k K; set "a(K b)" 1; set x [incr a($k\ b)]; set a(K\ b)}
foreach body {
  {set k K; set ::a(K) 1; unset ::a\($k); array names ::a}
  {set k K; set ::a(K) 1; unset ::a($k\); array names ::a}
  {set k K; set ::a(K) 1; set x [unset ::a\($k)]; array names ::a}
  {set k K; set ::a(K) 1; set x [unset ::a($k\)]; array names ::a}
  {set k K; set "::a(K b)" 1; unset ::a($k\ b); array names ::a}
} {catch {unset ::a}; t $body}
catch {unset a}
set k K; set a(K) 1; set a(L) 1
unset a\($k); puts [array names a]
set k L
unset a($k\); puts [array names a]
foreach body {
  {unset -no::x ::a(K)} {unset -nocomplain -nocomplain} {unset -x -- ::a(K)}
} {set ::a(K) 1; t $body; puts [array names ::a]}
