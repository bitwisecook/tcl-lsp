oo::class create Example {
    method length {} {
        return [string le abc]
    }
}
set instance [Example new]
puts [$instance length]
