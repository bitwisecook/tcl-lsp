oo::class create Base {
    method hello {} { return b }
}
oo::class create Kid {
    superclass Base
}
set k [Kid new]
puts [$k hello]
puts [[Kid new] hello]
proc run {} { return [[Kid create k1] hello] }
puts [run]
namespace eval other {
    oo::class create Kid {
        method greet {} { return o }
    }
    puts [[Kid new] greet]
}
