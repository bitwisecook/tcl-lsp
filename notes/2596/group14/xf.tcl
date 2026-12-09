oo::class create Base {
    method greet {} { return b }
}
oo::class create Kid {
    superclass Base
}
set k [Kid new]
puts [$k greet]
puts [[Kid new] greet]
proc run {} { return [[Kid create k1] greet] }
puts [run]
namespace eval other {
    oo::class create Kid {
        method greet {} { return o }
    }
    puts [[Kid new] greet]
}
