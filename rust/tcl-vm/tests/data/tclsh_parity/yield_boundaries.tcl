proc t s {set r [catch {uplevel #0 $s} m]; puts [list $s $r $m $::errorCode]}
interp create k
t {yield 1}
t {coroutine a interp eval {} {yield 1}}
t {coroutine a k eval {yield 1}}
t {k eval {coroutine a eval {yield 1; yield 2}}}
t {k eval a}
interp alias k up {} yield
t {coroutine a k eval {up 1}}
t {proc a {} {return proc}; coroutine a eval {yield 5; yield 6}}
t {a}
t {coroutine a eval {yield 7}}
t {a; info commands a}
t {coroutine a eval {yield 1; rename a {}; yield 3; puts no}}
t {coroutine a eval {error foo bar {A B}}}
puts $errorInfo
