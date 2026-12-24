### un1
proc p {é} {set k "日本"; set l "é b"; puts "é$k\}"; puts "日$l[string length é]日"; if {${é} eq $k} {puts ü}; if {[string length ${é}] == 0} {puts é}; if {[string length "é${é}"] == 0} {puts é}; if {[string length é${é}] == 0} {puts é}; foreach x $l {puts "é$x"}; if $k==1 {puts é} else {puts ü}; append q "é$k "; puts [expr {"é b"}]; puts [expr {[expr {"日"}]}]; puts é[expr {1+2}]日; return [expr {1 ? "é b" : ""}]}
catch {p 日本} m; puts $m; catch {p {}} m; puts $m
### un2
proc p {} {set k 5; puts "日\x4$k"; puts "\u65e$k"; puts "é$$k"; if é$k {puts a}; puts [expr {[expr {$k > 1}]é}]}
catch p m; puts $m
### un3
proc p {a} {if {[string length $a;é] == 0} {puts é}; if {[string length $a é] == 0} {puts é}}
catch {p {}} m; puts $m
