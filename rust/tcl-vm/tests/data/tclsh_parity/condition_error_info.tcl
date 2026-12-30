# errorInfo of a failing expression, by how its command came to evaluate it.
set e 1/0
proc pe e {expr $e}
proc pl {} {expr {1/0}}
proc pi e {if $e {}}
proc pj {} {if {1/0} {}}
proc pw e {while $e {break}}
proc pc e {set c "if {$e} {}"; eval $c}
foreach s {{expr $e} {expr 1/0} {expr {1/0}} {expr 1 / 0} {pe $e} pl {pi $e} pj {pw $e} {pc $e} {if $e {}} {if {1/0} {}} {eval {if {1/0} {}}} {eval {if $e {}}} {eval {expr $e}} {while $e {}} {lindex a $e} {for {} $e {} {}}} {
 catch $s; puts "== $s: $errorInfo"
}
proc bad {} {error x}
foreach e {{1+} {[bad]} {1/0} {a b}} {
 proc xb e {
  if $e {}
 }
 proc xw e {
  while $e {break}
 }
 proc xs e {
  if [set e] {}
 }
 proc xt e {
  if [bad] {}
 }
 foreach p {xb xw xs xt} {catch {$p $e}; puts "== $p $e: $errorInfo"}
 catch {if $e {}}; puts "== top $e: $errorInfo"
}
