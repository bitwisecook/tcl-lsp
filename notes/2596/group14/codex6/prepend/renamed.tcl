oo::class create Actual {
    method greet {} { return a }
    self method make args { return [Actual new] }
}
oo::class create Kid { method hello {} { return k } }
interp alias {} Kid {} Actual make
puts [[Kid new] hello]
