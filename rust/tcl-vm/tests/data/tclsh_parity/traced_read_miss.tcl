proc t {label script} {
    set code [catch {uplevel #0 $script} m]
    puts "$label: $code [list $m] [list $::errorCode]"
}
proc toscalar {n args} { uplevel 1 [list unset $n]; uplevel 1 [list set $n scalar] }
proc toarray {n args} { set e $n; append e (z); uplevel 1 [list unset $n]; uplevel 1 [list set $e 1] }
proc drop {n args} { uplevel 1 [list unset $n] }
foreach {label how} {elem-to-scalar toscalar elem-to-array toarray elem-gone drop} {
    catch {unset a}; array set a {}
    trace add variable a(k) read [list $how a]
    t $label {set a(k)}
    catch {unset a}; array set a {}
    trace add variable a(k) read [list $how a]
    set nm a(k)
    t $label-stk {set $nm}
    proc p {how} {
        array set a {}
        trace add variable a(k) read [list $how a]
        set a(k)
    }
    t $label-local [list p $how]
}
foreach {label how} {scalar-to-array toarray scalar-gone drop} {
    catch {unset x}; set x 1
    trace add variable x read [list $how x]
    t $label {set x}
    proc q {how} {
        set x 1
        trace add variable x read [list $how x]
        set x
    }
    t $label-local [list q $how]
}
