rename ::oo::define::method {}
proc ::oo::define::method {name args body} {puts ignored}
oo::class create Example {
    method length {} {
        return [string le abc]
    }
}
