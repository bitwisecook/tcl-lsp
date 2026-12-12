namespace eval ns {
    proc length {} {
        set value [string le abc]
        return $value
    }
}
puts [ns::length]
