# every walk of a dictionary, with a body that changes the walked variable
if {![llength [info commands dict]]} {puts "no dict"; exit}
# The results are long: a sum of each group is compared. To see them, print $text.
proc sum {text} {
    set sum 0
    foreach char [split $text ""] {set sum [expr {($sum * 31 + [scan $char %c]) % 1000003}]}
    return $sum
}
set changes {
    {lappend A q} {lappend A q r} {set A x} {set A {x y}} {unset A} {dict set A a 9} {dict unset A b}
    {llength $A} {lindex $A 1; lappend A z} {append A " s t"} {dict lappend A b 5} {array set A {x y}}
    {set k new; set v new} {unset -nocomplain k v} {set A [list $k $v]} {foreach v $A {lappend A $v}}
    {dict for {k v} $A {lappend A $k $v}} {llength $A; unset A} {string length $A; lset A 0 y}
    {dict set A $k $A} {dict append A a $A} {expr {[llength $A] + 1}; set A 5} {eval lappend A $A}
}
set walks {
    {dict for {k v} $A {lappend out $k $v; BODY}}
    {dict filter $A script {k v} {lappend out $k $v; BODY; expr 1}}
    {dict filter $A script {A v} {lappend out $v; BODY; expr 1}}
    {dict with A {lappend out $a; BODY}}
    {dict update A a k b v {lappend out $k; BODY}}
    {dict for {A v} $A {lappend out $A $v; BODY}}
    {dict for {k A} $A {lappend out $k $A; BODY}}
    {foreach {k v} $A {lappend out $k $v; BODY}}
    {foreach {k v} $A x $A {lappend out $k $v $x; BODY}}
    {dict merge $A [dict create {*}$A]}
}
if {[package vsatisfies [info patchlevel] 8.6-]} {
    # tclsh 8.5 itself fails on the first of these.
    lappend walks {dict update A a A b v {lappend out $v; BODY}} {dict map {k v} $A {lappend out $k $v; BODY; set v}} \
        {dict map {A v} $A {lappend out $A $v; BODY; set v}} \
        {lmap {k v} $A {lappend out $k $v; BODY}}
}
proc dynamic {length} {expr {$length + 1000}}
proc number {} {global n; set n}
foreach walk $walks {
    set sums {}
    foreach change $changes {
        set text {}
        foreach how {proc global} {
            set script [string map [list BODY $change] $walk]
            # Values made at run time: a literal would hold a reference.
            set make {
                catch {unset A}; catch {unset k}; catch {unset v}; set out {}
                set A [dict create a [dynamic 1] b [dynamic 2] c [dynamic 3]]
            }
            set report {
                set shown [expr {[info exists A] ? ([array exists A] ? [array get A] : $A) : "none"}]
                list $code $result $out $shown
            }
            set test "$make\nset code \[catch {$script} result\]\n$report"
            if {$how eq "proc"} {
                catch {rename t {}}
                proc t {} $test
                lappend text [t]
            } else {
                lappend text [eval $test]
            }
        }
        lappend sums [sum $text]
    }
    puts "$walk $sums"
}
# a dictionary whose key is the dictionary variable itself
proc self {} {set d [dict create d [dynamic 4] e [dynamic 5]]; catch {dict with d {lappend r $d $e}} m; list $m $d $e $r}
puts [self]
# write traces that change the variable they are on
foreach change {{unset ::T} {set ::T x} {lappend ::T q} {llength $::T}} {
    set sums {}
    foreach command {{dict set T a [dynamic 7]} {dict unset T a} {dict incr T a} {dict append T a z} {dict lappend T a z}
                     {dict with T {set a [dynamic 8]}} {dict update T a x {set x [dynamic 9]}} {lappend T u v} {dict for {k T} {a 1 b 2} {set T}}
                     {dict for {T v} {a 1 b 2} {set v}}} {
        set text {}
        foreach op {read write {read write}} {
            catch {unset T}; set T [dict create a [dynamic 1] b [dynamic 2]]
            trace add variable T $op "[list apply [list args $change]];#"
            lappend text [catch $command m] $m [info exists T]
            trace remove variable T $op "[list apply [list args $change]];#"
        }
        lappend sums [sum $text]
    }
    puts "$change $sums"
}
