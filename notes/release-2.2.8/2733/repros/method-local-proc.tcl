oo::class create Example {
    method length {} {
        proc string {subcommand argument} {return local}
        return [string le abc]
    }
}
set instance [Example new]
puts [$instance length]
