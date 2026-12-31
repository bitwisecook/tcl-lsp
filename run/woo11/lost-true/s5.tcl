oo::class create X {method z {} {}}
oo::class create C {method k {} {}}
if 1 {oo::define C {self mixin X}}
[C new] z
