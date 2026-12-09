oo::class create Base {
    method hello {} { return b }
}
oo::class create Kid {
    superclass Base
}
oo::class create Sealed {
    self unexport new
    method greet {} { return s }
}
namespace eval other {
    oo::class create Kid {
        method greet {} { return o }
    }
    puts [[Kid new] greet]
}
proc run {} { return [[Kid create k1] hello] }
puts [[Kid new] hello]
puts [run]
puts [[other::Kid new] greet]
puts [catch {[Sealed new] greet}]
puts [catch {[Kid make] greet}]
