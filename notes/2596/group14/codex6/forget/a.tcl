oo::class create Kid { method greet {} { return global } }
namespace eval pkg {
    oo::class create Kid { method greet {} { return pkg } }
    namespace export Kid
}
namespace eval other {
    puts [[Kid new] greet]
    namespace import ::pkg::Kid
    puts [[Kid new] greet]
    namespace forget ::pkg::Kid
    puts [[Kid new] greet]
}
