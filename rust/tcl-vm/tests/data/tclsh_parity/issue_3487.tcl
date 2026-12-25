# #3487: TclVM: error text for a value that is not a boolean differs from Tcl
set m {1 + 0}
puts [catch {if {$m} {}} r]:$r
puts [catch {expr {$m && 1}} r]:$r
proc p {a} {if {!$a} {}}
puts [catch {p abc} r]:$r
proc p {a} {if {!$a && 0} {}}
puts [catch {p abc} r]:$r
proc p {a} {while {!$a} {}}
puts [catch {p abc} r]:$r
puts [catch {expr {!"abc"}} r]:$r
proc t {b} {proc p a "set r x; $b"; catch {p abc} m; puts "$b => $m"}
foreach e {{!$a} {!$a && 0} {!$a || 0} {1 && !$a} {0 || !$a} {!$a ? 1 : 2} {!!$a} {!!$a && 1} {1 ? !$a : 0} {(!$a)} {!($a)} {!$a == 1} {!($a && 1)} {!-$a} {!$a && 1 || 0} {1 ? !$a && 1 : 0}} {
  t "if {$e} {}"; t "expr {$e}"; t "while {$e} break"; t "for {} {$e} {} break"
}
