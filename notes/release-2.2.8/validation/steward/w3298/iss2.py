import re,subprocess,sys
from val import go
P={}
for i in (3353,3354,3355,3356,3357):
    b=subprocess.run(['gh','api',f'repos/bitwisecook/tcl-lsp/issues/{i}','--jq','.body'],capture_output=True,text=True).stdout.replace('\r','')
    print('####',i,'\n'.join([l for l in b.split('\n') if l.strip()][:26])[:1500])
    for n,m in enumerate(re.findall(r'```tcl\n(.*?)\n```',b,re.S),1):P[f'{i}.{n}']=m
go(P,sys.argv[1:],('8.6','9.1'))
