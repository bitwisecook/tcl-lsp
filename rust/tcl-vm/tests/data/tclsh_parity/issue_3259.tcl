# #3259: Runtimes: argument-count errors ignore renamed, qualified and aliased command names
proc t {l s} {catch {uplevel #0 $s} m; puts "$l: $m"}
rename llength ll2;                  t renamed {ll2 a b};  rename ll2 llength
                                     t qualified {::llength a b}
interp alias {} sl {} string length; t alias {sl}
proc pp {a b} {}; interp alias {} pa {} pp 1; t alias-proc {pa}
