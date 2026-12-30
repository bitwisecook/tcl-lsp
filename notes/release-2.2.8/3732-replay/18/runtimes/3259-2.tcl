proc t {l s} {catch {uplevel #0 $s} m; puts "$l: $m"}
rename llength ll2;                  t renamed {ll2 a b};  rename ll2 llength
                                     t qualified {::llength a b}
interp alias {} sl {} string length; t alias {sl}
proc pp {a b} {}; interp alias {} pa {} pp 1; t alias-proc {pa}
rename array {my array}; t q {{my array} set}
rename {my array} arr2; t def {arr2 default set a}
