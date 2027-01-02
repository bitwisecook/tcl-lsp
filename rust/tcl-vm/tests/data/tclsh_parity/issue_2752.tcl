# #2752: 9.1's `interp set path varName ?value?` and `child set varName ?value?`.
proc t s {set ::errorCode NONE; set c [catch {uplevel #0 $s} m]; puts "$s -> $c <$m>[expr {$c == 1 ? " $::errorCode" : {}}]"}
interp create c; interp create {c d}; interp create -safe s
if {[info tclversion] < 9.1} {foreach x {{interp set c x 1} {interp set {} x} {c set x 1} {c set x}} {puts "$x -> [catch $x]"}; exit}
foreach x {{interp set c x 42} {interp set c x} {c set x} {c set x 43} {c set y} {interp set c y} {interp set {c d} q 1} {c eval {d set q}} {interp set {} top 9} {set top} {interp set c a(1) z} {c eval {array get a}} {c set a} {c set a 5} {interp set} {interp set c} {interp set c x 1 2} {c set} {c set x 1 2} {interp set nosuch x} {interp set c ::ns::x 1} {interp set c {a(b c)} 3} {c eval {set {a(b c)}}} {s set x 1} {interp set s x} {s eval {interp set {} x 7}} {interp set c {} e} {c eval {set {}}} {interp se c x} {c se x} {interp set c x {}} {c set x}} {t $x}
# The result is the variable's value once its write traces have run.
foreach p {{} c {c d}} {
    interp eval $p {
        trace add variable changed write {apply {{n i op} {upvar 1 $n v; set v <$v>}}}
        trace add variable gone write {apply {{n i op} {upvar 1 $n v; unset v}}}
        trace add variable refused write {apply {args {error no}}}
        trace add variable read read {apply {{n i op} {upvar 1 $n v; append v +}}}
        trace add variable e(k) write {apply {{n i op} {upvar 1 $n v; set v($i) <$v($i)>}}}
    }
    foreach v {changed gone refused read e(k)} {t [list interp set $p $v 5]; t [list interp set $p $v]; t [list interp set $p $v 6]}
}
t {c set changed 7}; t {c set gone 7}; t {c set refused 7}; t {c set e(k) 7}
# A write trace may delete the interpreter it runs in.
interp create z; z alias bye interp delete z; z eval {trace add variable v write {apply {args bye}}}
t {interp set z v 1}; t {interp exists z}
# Neither form runs the interpreter's own `set`.
c eval {rename set mine}; t {c set x 8}; t {interp set c x}
proc cp {} {interp set c zz 11; c set zz}; t cp; c eval {const K 1}; t {c set K 2}
interp delete c; t {interp set c x}
