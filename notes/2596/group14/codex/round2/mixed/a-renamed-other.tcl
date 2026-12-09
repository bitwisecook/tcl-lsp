oo::class create Kid {
    method greet {} { return k }
}
puts [[Kid new] greet]
namespace eval other {
    puts [[Kid new] hello]
}
