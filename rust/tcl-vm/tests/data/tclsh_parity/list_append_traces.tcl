# The traces that lset, ledit, lpop and append with several values run.
proc note {op args} { lappend ::seen $op }
proc value {name element op} {
    upvar 1 $name v
    if {[string equal $element {}]} { lappend ::seen $v } else { lappend ::seen $v($element) }
}
proc fail args { error boom }
proc late args { if {[incr ::count] == 2} { error late } }
proc mark {name element op} {
    upvar 1 $name v
    if {[string equal $element {}]} { append v ! } else { append v($element) ! }
}
proc relist {name element op} {
    upvar 1 $name v
    if {[string equal $element {}]} { set v {p q r} } else { set v($element) {p q r} }
}
proc drop {name element op} {
    upvar 1 $name v
    if {[string equal $element {}]} { unset v } else { unset v($element) }
}
proc show {label code message} { puts "$label: $code <$message> seen <$::seen>" }

# Each script runs on a local, a local element and a global, and on a name
# computed at run time.
proc each {label ops callback script {forms {local element global}}} {
    foreach {form var setup} {local x {} element a(k) {} global ::g {}} {
        if {[lsearch -exact $forms $form] < 0} continue
        foreach {way text} [list direct $script computed "set name {$var}; [string map {VAR $name} $script]"] {
            if {[string equal $form-$way global-computed]} continue
            set ::seen {}
            set ::count 0
            set text [string map [list VAR $var] $text]
            set read [string map [list VAR $var] {[catch {set VAR} now] $now}]
            catch {unset ::g}
            proc run {} "
                $setup
                set $var {a b c}
                trace add variable $var [list $ops] [list $callback]
                set code \[catch {$text} message]
                trace remove variable $var [list $ops] [list $callback]
                show {$label $form $way} \$code \$message
                puts \"   now $read\"
            "
            run
        }
    }
}
set scripts {lset {lset VAR 0 z} lsetnested {lset VAR 1 0 z} lsetrange {lset VAR 7 z}}
if {[info tclversion] >= 9.0} {
    lappend scripts ledit {ledit VAR 0 0 z} lpop {lpop VAR} lpoprange {lpop VAR 7}
}
foreach {label script} $scripts {
    each "$label read" read {note read} $script
    each "$label both" {read write} note $script
    each "$label fail" read fail $script
    each "$label relist" read relist $script
    each "$label drop" read drop $script
    each "$label writefail" write fail $script
}
foreach {label script} {append {append VAR 1 2 3} appendone {append VAR 1} appendempty {append VAR {} 1 {}}} {
    each "$label write" write value $script
    each "$label read" read {note read} $script
    each "$label fail" write fail $script
    each "$label late" write late $script
    each "$label mark" write mark $script
    if {![string equal $label appendone]} { each "$label drop" write drop $script {element global} }
}
proc unset_start {} {
    set ::seen {}
    trace add variable n write value
    append n 1 2 3
    show unset 0 $n
    array set arr {j 1}
    set ::seen {}
    trace add variable arr write value
    append arr(k) 1 2
    show array 0 $arr(k)
}
unset_start
foreach command {{append miss(k) 1 2} {lset nosuch 0 a}} { puts "$command: [catch $command message] $message" }
# The command form of append, and where a trace leaves no value.
interp alias {} add {} append
proc forms {} {
    foreach {label ops callback} {value write value mark write mark drop write drop late write late read read fail} {
        foreach values {1 {1 2} {{} 1}} {
            if {[string equal $label-$values drop-1]} continue
            set ::seen {}
            set ::count 0
            set t start
            trace add variable t $ops $callback
            set code [catch {eval [list add t] $values} message]
            catch {trace remove variable t $ops $callback}
            show "alias $label $values" $code $message
            puts "   now [info exists t]"
        }
    }
}
forms
