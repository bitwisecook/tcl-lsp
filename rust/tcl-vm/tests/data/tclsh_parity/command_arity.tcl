# The words an argument-count error prints for a call that a rename, an alias,
# an ensemble or a forward redirects.
proc t {args} {
    foreach script $args {
        catch {uplevel #0 $script} message
        puts [list $script $message]
    }
}
foreach command {
    after append apply array binary close dict encoding eof fblocked
    fconfigure file flush format gets info join lappend lassign
    lindex linsert list llength lrange lrepeat lreplace lreverse lsearch lset
    lsort namespace open package puts regexp regsub scan seek source
    split subst switch tell time trace unset uplevel upvar while
} {
    if {[info commands $command] == ""} continue
    foreach words {{} {a b c d e f g h i}} {
        if {$words != "" && [string match {[aeso][fxop][tceu]*} $command]} continue
        rename $command {r x}
        set failed [catch {eval [list {r x}] $words} renamed]
        rename {r x} $command
        interp alias {} al {} $command
        catch {eval al $words} aliased
        catch {eval ::$command $words} qualified
        foreach message [list $renamed $aliased $qualified] {
            if {[string match "wrong # args*" $message]} {puts $message}
        }
    }
}
interp alias {} l1 {} lindex
interp alias {} l2 {} lrange {a b c}
interp alias {} l3 {} lrange {a b c} 0
interp alias {} l4 {} lrange {a b c} 0 1 2
interp alias {} sl {} string length
interp alias {} si {} string index abc
interp alias {} ne {} namespace eval
interp alias {} l5 {} l1
interp alias {} {a b} {} lindex
t l1 l2 l3 l4 sl {sl a b} si {si 1 2} ne l5 {{a b}}
proc p {a {b 1} args} {}
proc q {a b} {}
proc {r s} {a} {}
interp alias {} pa {} p
interp alias {} qa {} q 1
interp alias {} qb {} q 1 2 3
t {switch -- a {}} {switch a}
t p q {q 1} {q 1 2 3} {{r s}} pa qa qb {if} {::if}
interp create k
k alias over q
k alias under lindex
t {k eval over} {k eval {over 1}} {k eval under}
interp delete k
if {[catch {rename e0 {}}] && ![catch {namespace ensemble create -command e0}]} {
    namespace eval en {
        proc a {x y} {}
        proc b args {llength}
        namespace export *
        namespace ensemble create
    }
    namespace ensemble create -command m1 -map {l lindex s {string length} a {::en::a 1} z {::en::a 1 2 3}}
    namespace ensemble create -command m2 -map {m m1}
    interp alias {} ea {} en
    interp alias {} eb {} en a
    interp alias {} ec {} en a 1
    t en {en a} {en a 1} {en b} {m1 l} {m1 s} {m1 a} {m1 z} m2 {m2 m} {m2 m l} {m2 m s} {m2 m a}
    t ea {ea a} eb ec {::en::a} {apply {{a b} {}} 1} {apply {{a args} {}}}
}
