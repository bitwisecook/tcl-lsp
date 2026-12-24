# #2752: 9.1's `interp set` and `$child set` read and write a variable there.
if {[info tclversion] < 9.1} {puts [catch {interp create k}]; puts [catch {k set x 1}]; exit}
proc t s {puts "[catch {uplevel #0 $s} m o] <$m> [expr {[dict exists $o -errorcode] ? [dict get $o -errorcode] : {}}]"; if {[dict exists $o -errorinfo]} {puts [dict get $o -errorinfo]}}
interp create k
k eval {interp create g}
t {interp set k x 42}
t {interp set k x}
t {k set x}
t {k set x {a b}}
t {k eval {set x}}
t {interp set {k g} y 5}
t {interp eval {k g} {set y}}
t {interp set {} z 7}
t {set z}
t {interp set k nope}
t {k set nope}
t {interp set k}
t {interp set k a b c}
t {k set}
t {k set a b c}
t {interp set missing x}
t {interp set k arr(1) one}
t {k eval {array get arr}}
t {interp set k arr 1}
t {interp set k arr}
t {interp set k ::ns::v 1}
k eval {trace add variable x write {apply {args {global seen; lappend seen $args}}}; rename set _s; proc set args {return hijacked}}
t {interp set k x 9}
t {k set x 10}
t {k eval {_s seen}}
k eval {trace add variable bad write {apply {args {error refused}}}}
t {interp set k bad 1}
interp create -safe s
t {interp set s v 1}
t {s eval {interp create q; interp set q v 2; interp set q v}}
proc inner {} {interp set {} local 3; return $local}
t inner
t {k se x}
