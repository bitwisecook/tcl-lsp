# An error leaving a child interpreter sets the errorInfo and errorCode of that
# interpreter, through eval, aliases and hidden commands, and a hidden command
# is logged as the release logs one.
proc show {l i s} {puts "$l [catch {interp eval $i $s} r] $r"}
interp create i
i eval {proc f {} {error x}}
catch {i eval f}
show after i {set errorInfo}
show code i {set errorCode}
show exists i {list [info exists ::errorInfo] [info exists ::errorCode] [info vars error*]}
puts parent:[info exists ::errorInfo]:$::errorInfo
i eval {catch {error inner}}
show inner i {set errorInfo}
catch {i eval {error E INFO CODE}}
show given i {list $errorInfo $errorCode}
catch {i eval {error y}}
i eval {unset errorInfo errorCode}
show unset i {info exists errorInfo}
catch {interp eval i {error z "" {A B}}}
show again i {list $errorInfo $errorCode}
interp create {i j}
catch {interp eval {i j} {error deep}}
show deep {i j} {set errorInfo}
show mid i {list $errorInfo $errorCode}
interp alias i al {} error fromparent
catch {i eval al}
show alias i {list $errorInfo $errorCode}
interp alias {} cross i f
catch cross
show cross i {set errorInfo}
interp create -safe s
catch {s eval {error safe}}
show safe s {set errorInfo}
catch {s invokehidden pwd extra}
show hidden s {list $errorInfo $errorCode}
catch {i eval {nosuch}}
show lookup i {list $errorInfo $errorCode}
interp create n
proc back {s} {catch {n eval $s} r; return $r}
interp alias n back {} back
puts [n eval {list [back {error deep}] $errorInfo $errorCode}]
puts [n eval {catch {error a "" A}; back {error deep}; list $errorInfo $errorCode}]
puts [n eval {catch {error a "" A}; back {set x 1}; list $errorInfo $errorCode}]
puts [n eval {catch {back {error b "" B}; error c "" C}; list $errorInfo $errorCode}]
n eval {proc f {} {error x "" X}; proc w args {global log; lappend log $args}}
catch {n eval f}
interp create h
h eval {proc f {a} {error "in $a"}; proc g {a} {return -code 5 x}}
foreach c {f g pwd} {h hide $c}
proc t s {set c [catch $s r]; puts [list $s $c $r]; puts "P<$::errorInfo>"; puts "C<[h eval {if {[info exists errorInfo]} {set errorInfo}}]>"; set ::errorInfo {}; h eval {set errorInfo {}} }
t {h invokehidden f {a b}}
t {h invokehidden f "x\ny $ \["}
t {h invokehidden f {}}
t {h invokehidden f}
t {h invokehidden pwd extra}
t {h invokehidden pwd [string repeat ab 100]}
t {h invokehidden -global f 1}
t {h invokehidden nosuch 1}
t {interp invokehidden h f 1}
interp create m
m eval {proc e {} {error m info code}; proc b {} {break}; proc r {} {return -code error rr}}
foreach c {e b r error} {m hide $c}
foreach s {{m invokehidden e} {m invokehidden b} {m invokehidden r} {m invokehidden error m info code} {m invokehidden error m}} {
 puts [list $s [catch $s r] $r $::errorInfo $::errorCode [m eval {list $errorInfo $errorCode}]]
}
puts end
