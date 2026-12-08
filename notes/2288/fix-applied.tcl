proc build {} { return {puts $secret} }
eval {+[build]}
