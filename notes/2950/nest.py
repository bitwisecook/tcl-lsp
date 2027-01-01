import sys
d=int(sys.argv[1]); s="set r0 1"
for i in range(1,d+1): s="set r%d [catch {%s} m]"%(i,s)
print("proc p {} {\n    %s\n    return $r%d\n}\np"%(s,d))
