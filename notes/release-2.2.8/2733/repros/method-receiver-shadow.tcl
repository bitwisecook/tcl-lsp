oo::class create Example {
    method length {} {
        return [string le abc]
    }
}
set instance [Example new]
namespace eval [info object namespace $instance] {
    proc string {subcommand argument} {return instance-local}
}
puts [$instance length]
