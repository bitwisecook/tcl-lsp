# which changes that change nothing rewrite the text of a dictionary
if {![llength [info commands dict]]} {puts "no dict"; exit}
# The results are long: a sum of each group is compared. To see them, print $all.
proc sum {text} {
    set sum 0
    foreach char [split $text ""] {set sum [expr {($sum * 31 + [scan $char %c]) % 1000003}]}
    return $sum
}
set texts [list "a  1   b 2" "a 1 b \$x" "a 1 b 2 a 3" "" "\n" "a {x  1}  b 2" "a  {}  b 2"]
set changes {
    {dict unset A nokey} {dict unset A a nokey} {dict update A nokey u {}} {dict update A nokey u nokey2 w {error boom}}
    {dict update A nokey u {set u 1}} {dict update A a u {}} {dict update A a u {unset -nocomplain u}} {dict update A a u {unset -nocomplain u; dict unset A a; set A "c  1"}}
    {dict with A {}} {dict with A {set A "c  1"; unset -nocomplain a b}} {dict with A {unset -nocomplain a b}} {dict with A {error boom}}
    {dict with A a {}} {dict with A a {unset -nocomplain x}} {dict with A a {set A "a {y  1}  b 2"; unset -nocomplain x}}
    {set A [dict merge $A]} {set A [dict merge $A {}]} {set A [dict merge $A {} "\n"]} {set A [dict merge {} $A]} {set A [dict merge $A {c 3}]}
    {set A [dict replace $A]} {set A [dict remove $A]} {set A [dict remove $A nokey]} {set A [dict filter $A key *]}
    {dict lappend A b} {dict append A b} {dict append A nokey} {dict append A b {}} {dict set A b 2}
}
foreach change $changes {
    set sums {}
    foreach text $texts {
        set all {}
        foreach how {procedure global eval} {
            set body "set A \$text; catch {$change} m; list \$A \$m"
            if {$how ne "global"} {
                if {$how eq "eval"} {set body "eval [list $body]"}
                proc t {text} $body
                set shown [t $text]
            } else {
                catch {unset A}; catch {unset a}; catch {unset b}; catch {unset u}; catch {unset x}
                set shown [eval $body]
            }
            lappend all $shown
        }
        lappend sums [sum $all]
    }
    puts "$change $sums"
}
foreach args {{key} {key a b} {k a} {v 1 2} {value} {value *} {key *}} {puts [list $args [catch {eval [list dict filter {a 1 b 2}] $args} m] $m]}
# an odd list is refused before the words are looked at
foreach change {{dict incr D a x} {dict incr D x y} {dict lappend D a 1} {dict append D x z} {dict set D a b 1} {dict unset D a b}} {
    foreach D {a {a 1 b} {x {a b c}}} {puts [list $change $D [catch $change m] $m $D]}
}
