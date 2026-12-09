oo::class create Actual { method greet {} { return a } }
oo::class create Kid { method hello {} { return k } }
puts [[Kid new] hello]
rename Kid Saved
interp alias {} Kid {} Actual
puts [[Kid new] hello]
puts [[Saved new] greet]
