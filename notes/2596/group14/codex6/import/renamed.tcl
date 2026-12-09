oo::class create Kid { method greet {} { return global } }
namespace eval pkg {
    oo::class create Kid { method hello {} { return pkg } }
    namespace export Kid
}
namespace eval other {
    puts [[Kid new] hello]
    namespace import ::pkg::Kid
    puts [[Kid new] hello]
}
