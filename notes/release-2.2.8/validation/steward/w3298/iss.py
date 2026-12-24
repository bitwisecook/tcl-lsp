import json,re,subprocess,sys
from val import go
P={}
for i in (3343,3344,3345,3346,3347,3349):
    b=subprocess.run(['gh','api',f'repos/bitwisecook/tcl-lsp/issues/{i}','--jq','.body'],capture_output=True,text=True).stdout.replace('\r','')
    for n,m in enumerate(re.findall(r'```tcl\n(.*?)\n```',b,re.S),1):P[f'{i}.{n}']=m
go(P,sys.argv[1:],('8.6','9.0'))
