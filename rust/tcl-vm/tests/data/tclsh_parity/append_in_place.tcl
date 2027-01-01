# append grows the text a variable alone holds; every other holder keeps its
# value, and the text reads as any other.
proc show {label args} {
    set out {}
    foreach arg $args { lappend out <$arg> }
    puts "$label: [join $out { | }]"
}
proc build {n piece} { set s {}; for {set i 0} {$i < $n} {incr i} { append s $piece }; return $s }
show build [build 5 ab] [string length [build 100 xyz]]
proc aliases {} {
    set a x; append a y; append a z
    set b $a; append a 1; append b 2; append a 3; append b 4
    show alias $a $b
    append a $a; append a $a $b $a; show self $a
    set l [list $a $b]; append a tail; show inlist $l $a
    set r [append a !]; append a ?; show result $r $a
    append r [append a 1] [append a 2]; show nested $r $a
    append a {} ""; show nothing $a
    append new first; append new second; append new third; show new $new
    append e {}; append e {}; show empty $e
}
aliases
proc types {} {
    set n 1; append n 2; append n 3; show number $n [expr {$n + 1}]; incr n; append n 0; append n 0
    show number $n [incr n] [string length $n]
    set l [list a b]; append l " c"; append l " {d e}"; show list [llength $l] [lindex $l 3]; append l " f"; show list $l
    lappend l g; append l h; append l i; lappend l j; show mixed $l [llength $l]
    set d 1.5; append d 2; append d 5; show double [expr {$d * 2}]
    set t tr; append t u; append t e; show bool [expr {$t ? "yes" : "no"}]; append t x; show bool $t
    set s ab; append s cd; append s ef
    show string [string index $s 2] [string range $s 1 end-1] [string first d $s] [string equal $s abcdef]
    append s gh; show compare [string compare $s abcdefgh] [string match abc* $s] [regexp {^a.*h$} $s] [expr {$s eq "abcdefgh"}]
    append s " 1"; append s " 2"; show split [split $s] [string toupper $s]
    set c "set"; append c " q"; append c " 7"; show script [eval $c] $q; append c 8; show script [eval $c]
    set p "a-"; append p %; append p d; show format [format $p 3]; append p %d; show format [format $p 3 4]
}
types
proc texts {} {
    set u \u00e9; append u \u20ac; append u z; show unicode [string length $u] [scan [string index $u 1] %c]
    append u \u0000; append u end; show nul [string length $u] [string first \u0000 $u]
    set b [binary format c3 {1 2 3}]; append b [binary format c 200]; append b [binary format c2 {201 202}]
    binary scan $b c* values
    show bytes [string length $b] $values
    append b A; append b \u0100; show wide [string length $b]
}
texts
proc places {} {
    global G A
    set G g; append G 1; append G 2; append ::G 3
    set A(k) a; append A(k) 1; append A(k) 2; set i k; append A($i) 3; append ::A(k) 4
    set keep $A(k); append A(k) 5
    show places $G $A(k) $keep
    upvar 0 A(k) link; append link 6; append link 7; append A(k) 8; show link $link $A(k)
    foreach x {1 2 3} { append x a; append x b; append all $x }; show loop $all
    set cmd append; $cmd all ! !; eval {append all ?}; show computed $all
}
places
proc traced {} {
    set s a; append s b; append s c
    set seen {}
    trace add variable s write {lappend seen W ;#}
    append s d; append s ef
    trace remove variable s write {lappend seen W ;#}
    append s g; show traced $seen $s
    proc change args { upvar 1 s s; set s <$s> }
    trace add variable s write change; show changed [append s h] $s
}
traced
proc refused args { return -code error refused }
proc blocked {} {
    set s a; append s b; append s c; trace add variable s write refused
    show blocked [catch {append s d} message] $message $s
}
blocked
show array [catch {array set arr {a 1}; append arr x} message] $message
proc arg {s} { append s 1; append s 2; return $s }
set given abc; show arg [arg $given] [arg literal] [arg literal] $given
if {[info tclversion] >= 8.5} {
    set d [dict create k a]; dict append d k b; dict append d k c; set keep $d; dict append d k d e; show dict $d $keep
    dict with d { append k f; append k g }; show with $d
}
if {[info tclversion] >= 9.0} {
    proc constant {} { set s a; append s b; append s c; const c $s; append s d; show const [catch {append c x} message] $message $c $s }
    constant
}
unset given; append given a; append given b; unset given; append given c; show unset $given
