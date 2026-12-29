# `incr` errors and 8.4's sums, `array` searches and order, and the names an
# `unset` trace sees, across the ways each command is evaluated.
proc code {} {expr {[info exists ::errorCode] ? $::errorCode : {}}}

set n 40; incr n; incr n 3000000000; puts a$n
set n 40; incr n 3000000000; puts b$n
set n 3000000000; incr n; puts c$n
set n 2147483647; incr n; puts d$n
set n 2147483646; incr n; incr n; puts e$n
set n 41; expr {$n+1}; incr n 3000000000; puts f$n
proc p {} {set n 40; incr n; incr n 3000000000; set n}; puts g[p]
proc p {} {set a(1) 40; incr a(1); incr a(1) 3000000000; set a(1)}; puts h[p]
proc p {} {set n 40; set m n; incr $m; incr $m 3000000000; set n}; puts i[p]
proc p {} {set n 2147483647; expr {$n+1}; incr n; set n}; puts j[p]
proc p {} {set n 40; set i incr; $i n; $i n 3000000000; set n}; puts k[p]
proc p {} {global g; set g 40;  incr g; incr g 3000000000; set g}; puts m[p]
proc p {} {set d 3000000000; set n 40;  incr n; incr n $d; set n}; puts n[p]
set n 3000000000; expr {$n+1}; incr n; puts o$n
set n [expr {3000000000+1}]; incr n; puts p$n
set n [expr {30+1}]; incr n 3000000000; puts q$n
set n [llength {a b}]; incr n 3000000000; puts r$n
set n 5; if {$n==5} {}; incr n 3000000000; puts s$n
set n 9223372036854775807; incr n; puts t$n
proc p {} {set n 40; trace add variable n read {list;#}; incr n; incr n 3000000000; set n}; puts l[p]
set m n; set n 40; incr $m; incr $m 3000000000; puts u$n
array unset a; set a(1) 40; incr a(1); incr a(1) 3000000000; puts v$a(1)
if 1 {set n 40; incr n; incr n 3000000000}; puts w$n

unset n m
foreach v {abc 1.5 {1 2} 0x} {
    foreach script {{set n $v; incr n} {set n 1; incr n $v} {set d [list k $v]; dict incr d k} {set d {k 1}; dict incr d k $v}} {
        if {[string match *dict* $script] && $tcl_version < 8.5} continue
        set errorCode {}
        catch $script message
        puts "$script|$v|$message|[code]"
        puts $errorInfo
        proc p v $script
        catch {p $v}
        puts $errorInfo
    }
}
proc p {} {incr a(k)}; catch p; puts $errorInfo
proc p k {incr a($k)}; catch {p k}; puts $errorInfo
proc p name {incr ${name}(k)}; catch {p a}; puts $errorInfo
proc p {} {set a(x) 1; incr a(k)}; catch p; puts $errorInfo

foreach script {{set a(nope)} {info exists a(nope)} {incr a(nope)} {unset a(nope)} {append a(x) b} {info exists a(x)}} {
    array unset a
    array set a {x 1}
    set s [array startsearch a]
    catch $script
    puts "$script: [catch {array nextelement a $s} message] $message"
    catch {array donesearch a $s}
}
array unset a
foreach k {zeta alpha mid beta q} {set a($k) 1}
puts [array names a]
puts [array get a]
puts [array names a *a]
puts [catch {array bogus a} message]$message
set b 5
puts [catch {array set b {k 1}} message]$message

proc tr args {puts "tr $args"}
foreach v [list d ::d ::ns::d] { foreach c {{unset V(x)} {set k x; unset V($k)} {set n V(x); unset $n} {unset ::V(x)} {unset -nocomplain V(x)} {unset -nocomplain V(x) V(y)} {eval {unset V(x)}} {eval unset V(x)} {unset V(q)} {unset V} {if 1 {unset V(x)}} {foreach q x {unset V($q)}} {set r [unset V(x)]}} {
 set c [string map [list V $v ::V ::[string trim $v :]] $c]
 namespace eval ns {}
 set ini "array set $v {x 1 y 2}; trace add variable $v unset tr;"
 puts "== $c"
 catch {unset $v}; set errorCode X; eval $ini; catch $c r; puts "$r|$errorCode"
 catch {unset $v};set errorCode X; proc p {} "$ini; $c"; catch p r; puts "P $r|$errorCode"
 catch {unset $v}; eval $ini; catch {eval $c}
}}
