oo::class create Actual {
    method greet {} { return a }
}
namespace eval other {
    proc Kid {args} { return [Actual new] }
}
