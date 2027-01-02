# Error traces of loops and `if` whose words hold substitutions.
proc t s {catch {uplevel #0 $s}; puts "$::errorInfo"; puts --}
set B {error e}
t {while 1 $B}
t {while 1 {error e}}
t {for {} 1 {} $B}
t {for $B 1 {} {}}
t {for {} 1 $B {}}
t {while {[error e]} $B}
t {while $B {}}
proc q {} {set B {error e}; while 1 $B}
t q
proc q {} {set B {error e}; for {} 1 {} $B}
t q
t {if 1 $B}
t {switch a a $B}
t {switch a "a {$B}"}
t {if 1 {error e; append x "b}}
t {if 0 {} else {error e; append x "b}}
t {if 1 {set y 1; error e; append x "b}}
t {proc q {} {if 1 {error e; append x "b}}; q}
t {if 1 {if 1 {error e; append x "b}}}
t {while 1 {if 1 {error e; append x "b}}}
