proc t {l s} {catch {uplevel #0 $s} m; puts "$l: $m"}
rename llength ll2;                  t renamed {ll2 a b};  rename ll2 llength
                                     t qualified {::llength a b}
interp alias {} sl {} string length; t alias {sl}
proc pp {a b} {}; interp alias {} pa {} pp 1; t alias-proc {pa}
interp alias {} dg {} dict; t dict {dg get}; interp alias {} dg2 {} dict get;  t dict2 {dg2}
rename array {my array}; t arr {{my array} set}; rename {my array} arr2; t arr2 {arr2 default set a}; t arr3 {arr2 set}
