oo::class create Kid {
    method hello {} { return k }
}
puts [[Kid new] hello]
namespace eval other {
    puts [[Kid new] greet]
}
