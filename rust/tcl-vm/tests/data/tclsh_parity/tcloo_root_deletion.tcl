# Deleting `oo::object` or `oo::class`, which descend from each other.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
foreach how {{rename ::oo::object {}} {rename ::oo::class {}} {oo::object destroy} {oo::class destroy}} {
    interp create k
    k eval {oo::class create A {destructor {puts bye}}; A create a}
    puts "$how: [catch {k eval $how} m] $m"
    foreach name {::a ::A ::oo::class ::oo::object} {puts "$name [llength [k eval [list info commands $name]]]"}
    puts "[catch {k eval {oo::class create B}} m] $m"
    interp delete k
}
