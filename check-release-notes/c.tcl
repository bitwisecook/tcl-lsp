interp create k; interp eval k {proc f {} {while 1 {}}}
puts [catch {after 200 {interp cancel k}; interp cancel k; interp eval k {set x 1}} m]$m
puts [catch {interp eval k {after 50; set y 2}} m]$m
