proc helper {value} {return $value}
rename helper saved
puts [saved before]
rename saved current
puts [current moved]
puts [catch {saved gone}]
rename current {}
puts [catch {current retired}]
