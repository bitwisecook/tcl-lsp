oo::class create Kid {
    method greet {} { return k }
}
puts [[Kid new] \
    greet]
