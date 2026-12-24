python3 - $1 $2 <<'P'
import json,sys
a,b=[json.load(open(x)) for x in sys.argv[1:]]
print('lost',[k for k in a if k in b and b[k][0]==b[k][1]!=a[k][0]]);print('gained',sum(a[k][0]==a[k][1]!=b[k][0] for k in a if k in b))
P
