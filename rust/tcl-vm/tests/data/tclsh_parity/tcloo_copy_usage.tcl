# The usage text of a `<cloned>` method, through an alias of `oo::copy`.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {set c [catch {uplevel #0 $s} m o]; puts "$c|$m|[expr {$c?[dict get $o -errorcode]:{}}]"; if {$c} {puts $::errorInfo}}
oo::class create Foo {method <cloned> {a b} {}}
Foo create foo
interp alias {} Bar {} oo::copy [Foo create foo2]
t {Bar bar}
t {oo::copy foo baz}
t {Bar}
t {info commands ba*}
