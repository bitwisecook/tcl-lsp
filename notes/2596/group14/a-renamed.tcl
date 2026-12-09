oo::class create Base {
    method hello {} { return b }
}
oo::class create Kid {
    superclass Base
    method hello {} { return "kid>[next]" }
}
puts [[Kid new] hello]
