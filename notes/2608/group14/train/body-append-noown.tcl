oo::class create M { method other {} {} }
oo::configurable create C {
    property p
    mixin -append M
}
puts mixins=[info class mixins C]
set o [C new]
puts [catch {$o configure -nope 1} msg]:$msg
