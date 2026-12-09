oo::class create Kid {
    self method make {} { return k }
}
puts [Kid make]
namespace eval other {
    puts [Kid make]
}
