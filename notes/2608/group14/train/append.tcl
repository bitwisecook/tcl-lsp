oo::class create M { method other {} {} }
oo::configurable create C {
    property p
    method configure args { return custom }
}
oo::define C mixin -append M
puts mixins=[info class mixins C]
set o [C new]
puts [catch {$o configure -nope 1} msg]:$msg
